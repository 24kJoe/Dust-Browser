//! The way back and forward of a tab whose page was closed to save memory. The engine forgets it together with the page.

use url::Url;

/// More steps than anybody goes back.
const LONGEST: usize = 50;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Trail {
    past: Vec<String>,
    future: Vec<String>,
}

/// One step as the engine tells it.
pub struct Step {
    pub url: String,
    /// The answer to a form that was sent.
    pub form: bool,
}

impl Trail {
    /// The engine's own list. None if something in it can't be opened again by its address.
    pub fn read(steps: &[Step], now: usize) -> Option<Self> {
        let here = steps.get(now)?;
        // What was sent with a form is not part of the address, unless it stands behind a question mark.
        if here.form && !here.url.contains('?') {
            return None;
        }
        let web = |s: &Step| Url::parse(&s.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        let past: Vec<_> = steps[..now].iter().skip_while(|s| s.url == "about:blank").collect();
        let future = &steps[now + 1..];
        if !past.iter().copied().chain(future).all(web) {
            return None;
        }
        let past = past[past.len().saturating_sub(LONGEST)..].iter().map(|s| s.url.clone()).collect();
        Some(Self { past, future: future.iter().take(LONGEST).map(|s| s.url.clone()).collect() })
    }

    /// Puts what the engine knows by now into what was kept from before.
    pub fn join(&mut self, new: Self) {
        if !new.past.is_empty() || !new.future.is_empty() {
            self.future = new.future;
        }
        self.past.extend(new.past);
        let extra = self.past.len().saturating_sub(LONGEST);
        self.past.drain(..extra);
    }

    pub fn has(&self, back: bool) -> bool {
        !if back { &self.past } else { &self.future }.is_empty()
    }

    /// Goes one step from this address, and gives the one to open.
    pub fn step(&mut self, back: bool, here: &str) -> Option<String> {
        if back {
            let to = self.past.pop()?;
            self.future.insert(0, here.to_owned());
            Some(to)
        } else {
            if self.future.is_empty() {
                return None;
            }
            self.past.push(here.to_owned());
            Some(self.future.remove(0))
        }
    }

    /// Someone went on to another page, so there is nothing ahead any more.
    pub fn went_on(&mut self) {
        self.future.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(urls: &[&str]) -> Vec<Step> {
        urls.iter().map(|u| Step { url: (*u).into(), form: false }).collect()
    }

    #[test]
    fn a_closed_page_keeps_its_way_back_and_forward() {
        let mut trail = Trail::default();
        trail.join(Trail::read(&steps(&["about:blank", "https://a.test/", "https://b.test/", "https://c.test/"]), 2).unwrap());
        assert_eq!((trail.has(true), trail.has(false)), (true, true));
        assert_eq!(trail.step(true, "https://b.test/").as_deref(), Some("https://a.test/"));
        assert!(!trail.has(true));
        assert_eq!(trail.step(false, "https://a.test/").as_deref(), Some("https://b.test/"));
        assert_eq!(trail.step(false, "https://b.test/").as_deref(), Some("https://c.test/"));
        assert_eq!(trail.step(false, "https://c.test/"), None);
    }

    #[test]
    fn closed_twice_it_still_knows_the_first_part() {
        let mut trail = Trail::read(&steps(&["https://a.test/", "https://b.test/", "https://c.test/"]), 1).unwrap();
        // Closed again without having gone anywhere: both ways stay.
        trail.join(Trail::read(&steps(&["https://b.test/"]), 0).unwrap());
        assert_eq!((trail.has(true), trail.has(false)), (true, true));
        // From b on to d, and closed there.
        trail.join(Trail::read(&steps(&["https://b.test/", "https://d.test/"]), 1).unwrap());
        assert!(!trail.has(false));
        assert_eq!(trail.step(true, "https://d.test/").as_deref(), Some("https://b.test/"));
        assert_eq!(trail.step(true, "https://b.test/").as_deref(), Some("https://a.test/"));
    }

    #[test]
    fn what_cannot_be_opened_again_is_not_closed() {
        let mut sent = steps(&["https://a.test/", "https://a.test/pay"]);
        sent[1].form = true;
        assert_eq!(Trail::read(&sent, 1), None);
        sent[1].url.push_str("?q=dust");
        assert!(Trail::read(&sent, 1).is_some(), "a search");
        assert_eq!(Trail::read(&steps(&["blob:https://a.test/1", "https://a.test/"]), 1), None);
        assert_eq!(Trail::read(&steps(&[]), 0), None);
    }
}
