//! The list of saved passwords. The secrets are sealed before they get here, so this file alone tells nobody a password.

use crate::{Url, address::is_local, json_file, site_rules::site_of};
use serde::{Deserialize, Serialize};
use std::{io, path::{Path, PathBuf}};

const LIMIT: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Login {
    pub id: usize,
    pub site: String,
    pub user: String,
    pub sealed: String,
    /// In seconds since 1970.
    pub at: u64,
    #[serde(default)]
    pub used: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    logins: Vec<Login>,
    /// Sites that are never asked about.
    never: Vec<String>,
}

pub struct Passwords {
    path: PathBuf,
    data: Kept,
}

/// Over an open connection anyone on the way could read a password or pose as the site.
pub fn may_keep(site: &str) -> bool {
    Url::parse(site).is_ok_and(|url| site_of(&url).is_some_and(|name| name == site) && (url.scheme() == "https" || is_local(&url)))
}

/// A display-only group. This must never be used to decide where credentials can be filled.
pub fn website_group(site: &str) -> Option<String> {
    let url = Url::parse(site).ok()?;
    if let Some(host) = url.domain() {
        let host = host.trim_end_matches('.');
        return Some(psl::domain_str(host).map(str::to_owned).unwrap_or_else(|| format!("{host}{}", url.port().map(|p| format!(":{p}")).unwrap_or_default())));
    }
    // Keep local addresses with different ports apart.
    Some(format!("{}{}", url.host_str()?, url.port().map(|p| format!(":{p}")).unwrap_or_default()))
}

impl Passwords {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("passwords.json");
        let mut data: Kept = json_file::load(&path)?;
        data.logins.retain(|l| may_keep(&l.site));
        Ok(Self { path, data })
    }

    fn save(&self) -> io::Result<()> {
        json_file::save(&self.path, &self.data)
    }

    pub fn all(&self) -> &[Login] {
        &self.data.logins
    }

    pub fn never(&self) -> &[String] {
        &self.data.never
    }

    pub fn get(&self, id: usize) -> Option<&Login> {
        self.data.logins.iter().find(|l| l.id == id)
    }

    /// The accounts of exactly this site, the one used last first.
    pub fn of(&self, site: &str) -> Vec<&Login> {
        let mut found: Vec<_> = self.data.logins.iter().filter(|l| l.site == site).collect();
        found.sort_by_key(|l| std::cmp::Reverse(l.used.max(l.at)));
        found
    }

    /// Adds an account, or gives it a new password.
    pub fn put(&mut self, site: &str, user: &str, sealed: String, now: u64) -> io::Result<()> {
        if self.set(site, user, sealed, now) { self.save() } else { Ok(()) }
    }

    fn set(&mut self, site: &str, user: &str, sealed: String, now: u64) -> bool {
        if !may_keep(site) {
            return false;
        }
        let next = self.data.logins.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        let room = self.data.logins.len() < LIMIT;
        match self.data.logins.iter_mut().find(|l| l.site == site && l.user == user) {
            Some(l) => (l.sealed, l.at) = (sealed, now),
            None if room => self.data.logins.push(Login { id: next, site: site.into(), user: user.into(), sealed, at: now, used: 0 }),
            None => return false,
        }
        true
    }

    /// Adds many at once. Says how many there was a place for.
    pub fn put_all(&mut self, many: Vec<(String, String, String)>, now: u64) -> io::Result<usize> {
        let count = many.into_iter().filter(|(site, user, sealed)| self.set(site, user, sealed.clone(), now)).count();
        self.save().map(|()| count)
    }

    /// Imports accounts without replacing a password already saved in this profile.
    /// The caller seals every secret before handing it to the store.
    pub fn bring_all(&mut self, many: Vec<(String, String, String)>, now: u64) -> io::Result<(usize, usize)> {
        let (mut added, mut skipped) = (0, 0);
        for (site, user, sealed) in many {
            if self.data.logins.iter().any(|login| login.site == site && login.user == user) {
                skipped += 1;
            } else if self.set(&site, &user, sealed, now) {
                added += 1;
            } else {
                skipped += 1;
            }
        }
        self.save().map(|()| (added, skipped))
    }

    /// Changes the name of an account, and its password if there is a new one. Two accounts of a site never have the same name.
    pub fn edit(&mut self, id: usize, user: &str, sealed: Option<String>, now: u64) -> io::Result<bool> {
        let Some(site) = self.get(id).map(|l| l.site.clone()) else { return Ok(false) };
        if self.data.logins.iter().any(|l| l.id != id && l.site == site && l.user == user) {
            return Ok(false);
        }
        if let Some(login) = self.data.logins.iter_mut().find(|l| l.id == id) {
            login.user = user.into();
            if let Some(sealed) = sealed {
                (login.sealed, login.at) = (sealed, now);
            }
        }
        self.save().map(|()| true)
    }

    pub fn used(&mut self, id: usize, now: u64) -> io::Result<()> {
        let Some(login) = self.data.logins.iter_mut().find(|l| l.id == id) else { return Ok(()) };
        login.used = now;
        self.save()
    }

    pub fn remove(&mut self, id: usize) -> io::Result<()> {
        self.data.logins.retain(|l| l.id != id);
        self.save()
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.data = Kept::default();
        self.save()
    }

    pub fn is_never(&self, site: &str) -> bool {
        self.data.never.iter().any(|s| s == site)
    }

    pub fn set_never(&mut self, site: &str, never: bool) -> io::Result<()> {
        self.data.never.retain(|s| s != site);
        if never && self.data.never.len() < LIMIT {
            self.data.never.push(site.into());
        }
        self.save()
    }
}

/// Passwords and pieces of them that everyone who guesses tries first.
const COMMON: [&str; 44] = ["password", "passw0rd", "qwerty", "azerty", "qwertz", "asdf", "zxcv", "1q2w3e", "1qaz", "iloveyou", "admin", "welcome", "letmein", "monkey", "dragon", "football", "baseball", "superman",
    "batman", "princess", "sunshine", "shadow", "master", "login", "hello", "secret", "whatever", "trustno1", "starwars", "michael", "jordan", "pokemon", "charlie", "donald", "freedom", "google", "facebook", "samsung", "computer",
    "internet", "abc123", "changeme", "ahmed", "mohamed"];

/// About how many bits someone has to guess. Runs like "abc" or "111", words everyone tries and the person's own name count for little.
pub fn strength(secret: &str, user: &str, host: &str) -> f64 {
    let mut rest = secret.to_lowercase();
    let own = [user.split('@').next().unwrap_or_default(), host.trim_start_matches("www.").split('.').next().unwrap_or_default()].map(str::to_lowercase);
    let mut words = 0;
    for word in COMMON.iter().copied().chain(own.iter().map(String::as_str).filter(|w| w.chars().count() > 2)) {
        while let Some(at) = rest.find(word) {
            rest.replace_range(at..at + word.len(), "");
            words += 1;
        }
    }
    let letters: Vec<char> = rest.chars().collect();
    // A letter that follows from the one before it adds nearly nothing.
    let fresh = letters.iter().enumerate().filter(|(i, c)| *i == 0 || !matches!(i64::from(u32::from(**c)) - i64::from(u32::from(letters[i - 1])), -1..=1)).count();
    let has = |test: fn(&char) -> bool| secret.chars().any(|c| test(&c));
    let kinds = [(has(char::is_ascii_lowercase), 26), (has(char::is_ascii_uppercase), 26), (has(char::is_ascii_digit), 10), (has(|c| c.is_ascii_punctuation() || *c == ' '), 32), (has(|c| !c.is_ascii()), 60)];
    let choices: u32 = kinds.iter().filter(|(there, _)| *there).map(|(_, many)| many).sum();
    fresh as f64 * f64::from(choices.max(2)).log2() + (letters.len() - fresh) as f64 + f64::from(words) * 6.0
}

/// Below this a password can be guessed in little time.
pub const WEAK: f64 = 50.0;

/// What a look through all passwords found.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Checkup {
    pub weak: Vec<usize>,
    /// Accounts that share a password, in groups.
    pub reused: Vec<Vec<usize>>,
}

pub struct Opened {
    pub id: usize,
    pub user: String,
    pub host: String,
    pub secret: String,
}

pub fn check(all: &[Opened]) -> Checkup {
    let mut same: std::collections::BTreeMap<&str, Vec<usize>> = Default::default();
    all.iter().for_each(|o| same.entry(&o.secret).or_default().push(o.id));
    Checkup { weak: all.iter().filter(|o| strength(&o.secret, &o.user, &o.host) < WEAK).map(|o| o.id).collect(), reused: same.into_values().filter(|ids| ids.len() > 1).collect() }
}

/// Makes a password. Every kind that was asked for is in it. `random` gives an even number below its argument.
pub fn make(length: usize, digits: bool, signs: bool, mut random: impl FnMut(usize) -> usize) -> String {
    // Without letters that look like each other.
    let mut kinds = vec!["abcdefghijkmnpqrstuvwxyz", "ABCDEFGHJKLMNPQRSTUVWXYZ"];
    if digits {
        kinds.push("23456789");
    }
    if signs {
        kinds.push("!#$%&*+-=?@_");
    }
    let all: Vec<char> = kinds.iter().flat_map(|k| k.chars()).collect();
    let length = length.clamp(8, 64);
    let mut made: Vec<char> = kinds.iter().map(|k| k.as_bytes()[random(k.len())] as char).collect();
    while made.len() < length {
        made.push(all[random(all.len())]);
    }
    for i in (1..made.len()).rev() {
        made.swap(i, random(i + 1));
    }
    made.into_iter().collect()
}

/// Whether the list of known leaks that starts like a password's fingerprint has the rest of it too. Made-up lines count zero.
pub fn is_leaked(list: &str, rest: &str) -> bool {
    list.lines().filter_map(|l| l.trim().split_once(':')).any(|(end, count)| end.eq_ignore_ascii_case(rest) && count.trim() != "0")
}

/// Reads the file that other browsers write their passwords to: site, name and password of each line.
pub fn read_csv(text: &str) -> Vec<(String, String, String)> {
    read_csv_report(text).0
}

/// Counts unsupported or incomplete records as well, so an import never reports them as saved.
pub fn read_csv_report(text: &str) -> (Vec<(String, String, String)>, usize) {
    let mut rows = table(text.trim_start_matches('\u{feff}')).into_iter();
    let Some(head) = rows.next() else { return (Vec::new(), 0) };
    let column = |names: &[&str]| head.iter().position(|h| names.contains(&h.trim().trim_start_matches('\u{feff}').to_lowercase().as_str()));
    let (Some(url), Some(user), Some(password)) = (column(&["url", "login_uri", "website"]), column(&["username", "login_username", "user"]), column(&["password", "login_password"])) else { return (Vec::new(), 0) };
    let (mut found, mut skipped) = (Vec::new(), 0);
    for row in rows {
        if row.iter().all(String::is_empty) { continue }
        let entry = (|| {
            let site = site_of(&Url::parse(row.get(url)?).ok()?)?;
            let password = row.get(password).filter(|p| !p.is_empty())?;
            may_keep(&site).then(|| (site, row.get(user).cloned().unwrap_or_default(), password.clone()))
        })();
        if let Some(entry) = entry { found.push(entry) } else { skipped += 1 }
    }
    (found, skipped)
}

/// Lines of cells between commas. A cell in quotes may hold commas, line ends and doubled quotes.
fn table(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        match c {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    if quoted { return Vec::new() }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_password_for_each_account() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Passwords::open(dir.path()).unwrap();
        let site = "https://bank.example";
        p.put(site, "ann", "one".into(), 1).unwrap();
        p.put(site, "bob", "two".into(), 2).unwrap();
        p.put(site, "ann", "three".into(), 3).unwrap();
        p.put("http://bank.example", "ann", "open".into(), 3).unwrap();
        p.put("https://bank.example/page", "ann", "path".into(), 3).unwrap();
        let mut p = Passwords::open(dir.path()).unwrap();
        assert_eq!(p.of(site).iter().map(|l| (l.user.as_str(), l.sealed.as_str())).collect::<Vec<_>>(), [("ann", "three"), ("bob", "two")]);
        // Another name of the same site is another site.
        assert!(p.of("https://login.bank.example").is_empty());
        p.used(2, 9).unwrap();
        assert_eq!(p.of(site)[0].user, "bob");
        p.remove(2).unwrap();
        assert_eq!(p.all().len(), 1);
        p.set_never("https://a.example", true).unwrap();
        assert!(p.is_never("https://a.example"));
        p.clear().unwrap();
        assert!(p.all().is_empty() && p.never().is_empty());
    }

    #[test]
    fn finds_weak_and_reused_passwords() {
        let o = |id, secret: &str| Opened { id, user: "nadia@mail.test".into(), host: "www.shopping.test".into(), secret: secret.into() };
        let found = check(&[o(1, "password123"), o(2, "k7#Vq9!mZr2$Lw"), o(3, "k7#Vq9!mZr2$Lw"), o(4, "Nadia2024!"), o(5, "aaaaaaaaaaaaaaaaaaaaaaaa"), o(6, "shopping-shopping-1"), o(7, "correct horse battery staple"), o(8, "")]);
        assert_eq!(found, Checkup { weak: vec![1, 4, 5, 6, 8], reused: vec![vec![2, 3]] });
    }

    #[test]
    fn makes_strong_passwords_of_every_kind() {
        let mut at = 7usize;
        let mut random = |below: usize| { at = at.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (at >> 33) % below };
        for length in [0, 8, 20, 900] {
            let made = make(length, true, true, &mut random);
            assert_eq!(made.len(), length.clamp(8, 64));
            assert!(made.chars().any(|c| c.is_ascii_digit()) && made.chars().any(|c| c.is_ascii_punctuation()) && made.chars().any(|c| c.is_uppercase()) && made.chars().any(|c| c.is_lowercase()));
        }
        assert!(strength(&make(20, true, true, &mut random), "ann", "a.test") > 80.0);
        assert!(make(30, false, false, &mut random).chars().all(char::is_alphabetic));
    }

    #[test]
    fn a_leak_is_found_by_the_rest_of_its_fingerprint() {
        let list = "0018A45C4D1DEF81644B54AB7F969B88D65:10\r\n00D4F6E8FA6EECAD2A3AA415EEC418D38EC:0\r\n";
        assert!(is_leaked(list, "0018a45c4d1def81644b54ab7f969b88d65"));
        assert!(!is_leaked(list, "00D4F6E8FA6EECAD2A3AA415EEC418D38EC") && !is_leaked(list, "FFF") && !is_leaked("", ""));
    }

    #[test]
    fn an_account_can_be_changed_but_not_into_another() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Passwords::open(dir.path()).unwrap();
        p.put("https://a.example", "ann", "one".into(), 1).unwrap();
        p.put("https://a.example", "bob", "two".into(), 1).unwrap();
        assert!(!p.edit(1, "bob", None, 5).unwrap());
        assert!(p.edit(1, "anna", Some("new".into()), 5).unwrap());
        assert_eq!((p.get(1).unwrap().user.as_str(), p.get(1).unwrap().sealed.as_str(), p.get(1).unwrap().at), ("anna", "new", 5));
    }

    #[test]
    fn reads_what_other_browsers_write() {
        let found = read_csv("\u{feff}name,url,username,password,note\r\nA,https://a.example/login?x=1,ann,\"p,\"\"q\n\",\r\nB,http://b.example/,bob,x,\r\nC,android://c,cat,y,\nD,https://d.example,,z,");
        assert_eq!(found, [("https://a.example".into(), "ann".into(), "p,\"q\n".into()), ("https://d.example".to_owned(), String::new(), "z".to_owned())]);
        assert!(read_csv("hello\nworld").is_empty());
        assert!(read_csv("").is_empty());
    }

    #[test]
    fn importing_keeps_existing_passwords_and_separates_profiles() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut first = Passwords::open(a.path()).unwrap();
        first.put("https://a.example", "ann", "existing-sealed".into(), 1).unwrap();
        let entries = vec![
            ("https://a.example".into(), "ann".into(), "imported-sealed".into()),
            ("https://a.example".into(), "bob".into(), "new-sealed".into()),
            ("https://a.example".into(), "bob".into(), "duplicate-sealed".into()),
        ];
        assert_eq!(first.bring_all(entries.clone(), 2).unwrap(), (1, 2));
        assert_eq!(first.of("https://a.example").iter().find(|l| l.user == "ann").unwrap().sealed, "existing-sealed");
        assert_eq!(first.bring_all(entries.clone(), 3).unwrap(), (0, 3));
        let mut second = Passwords::open(b.path()).unwrap();
        assert_eq!(second.bring_all(entries, 2).unwrap(), (2, 1));
        assert_eq!(Passwords::open(a.path()).unwrap().all().len(), 2);
        assert_eq!(Passwords::open(b.path()).unwrap().of("https://a.example").iter().find(|l| l.user == "ann").unwrap().sealed, "imported-sealed");
    }

    #[test]
    fn password_exports_accept_quoted_bom_headers_and_refuse_incomplete_quotes() {
        assert!(read_csv("url,username,password\nhttps://a.example/login,ann,\"unfinished").is_empty());
        assert_eq!(read_csv("\u{feff}\"url\",\"username\",\"password\"\r\nhttps://a.example/login,ann,\"a,\"\"b\"\"\""), vec![("https://a.example".into(), "ann".into(), "a,\"b\"".into())]);
        assert_eq!(read_csv("url,username,password,httpRealm,formActionOrigin\nhttps://firefox.example,ann,fox,,https://firefox.example"), vec![("https://firefox.example".into(), "ann".into(), "fox".into())]);
    }
    #[test]
    fn google_exports_keep_unicode_spaces_quotes_and_line_endings_and_count_skips() {
        let text = "\u{feff}name,url,username,password,note\r\nGoogle,https://accounts.google.com/login,أحمد,\"  p,\"\"quoted\"\"\r\nكلمة  \",ignored\r\nEmpty,https://empty.example,,secret,\r\nHTTP,http://plain.example,x,skip,\r\nApp,android://app,x,skip,\r\nMissing,https://missing.example,x,,\r\nBad,invalid,x,skip,\r\n\r\n";
        let (rows, skipped) = read_csv_report(text);
        assert_eq!(skipped, 4);
        assert_eq!(rows, vec![("https://accounts.google.com".into(), "أحمد".into(), "  p,\"quoted\"\r\nكلمة  ".into()), ("https://empty.example".into(), "".into(), "secret".into())]);
        assert_eq!(read_csv_report("password,username,url,name\npass,user,https://reordered.example,path"), (vec![("https://reordered.example".into(),"user".into(),"pass".into())],0));
        assert_eq!(read_csv_report("url,username,password\nhttps://a.example,x,valid\nhttps://b.example,y,\"broken"), (vec![],0));
    }

    #[test]
    fn bulk_import_reports_capacity_without_replacing_existing_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = Passwords::open(dir.path()).unwrap();
        let rows = (0..LIMIT + 5).map(|n| ("https://accounts.example".into(), format!("user{n}"), format!("sealed-{n}"))).collect::<Vec<_>>();
        assert_eq!(vault.bring_all(rows.clone(), 1).unwrap(), (LIMIT, 5));
        assert_eq!(vault.bring_all(rows, 2).unwrap(), (0, LIMIT + 5));
        assert_eq!(vault.all().len(), LIMIT);
        assert_eq!(vault.all()[0].sealed, "sealed-0");
        assert_eq!(Passwords::open(dir.path()).unwrap().all().len(), LIMIT);
    }

    #[test]
    fn website_groups_follow_public_suffixes_without_changing_login_origins() {
        for (site, group) in [
            ("https://accounts.google.com", "google.com"),
            ("https://www.google.com", "google.com"),
            ("https://login.example.co.uk", "example.co.uk"),
            ("https://alice.github.io", "alice.github.io"),
            ("https://bob.github.io", "bob.github.io"),
            ("https://google.com.attacker.example", "attacker.example"),
            ("http://localhost:8080", "localhost:8080"),
            ("http://127.0.0.1:8080", "127.0.0.1:8080"),
            ("http://127.0.0.1:9090", "127.0.0.1:9090"),
            ("https://[::1]:8443", "[::1]:8443"),
        ] { assert_eq!(website_group(site).as_deref(), Some(group), "{site}"); }
        assert_eq!(website_group("not a site"), None);
        let dir = tempfile::tempdir().unwrap();
        let mut vault = Passwords::open(dir.path()).unwrap();
        vault.put("https://accounts.google.com", "a", "sealed".into(), 1).unwrap();
        assert!(vault.of("https://www.google.com").is_empty());
        assert_eq!(vault.get(1).unwrap().site, "https://accounts.google.com");
    }

}
