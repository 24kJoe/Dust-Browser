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

/// Reads the file that other browsers write their passwords to: site, name and password of each line.
pub fn read_csv(text: &str) -> Vec<(String, String, String)> {
    let mut rows = table(text).into_iter();
    let Some(head) = rows.next() else { return Vec::new() };
    let column = |names: &[&str]| head.iter().position(|h| names.contains(&h.trim().trim_start_matches('\u{feff}').to_lowercase().as_str()));
    let (Some(url), Some(user), Some(password)) = (column(&["url", "login_uri", "website"]), column(&["username", "login_username", "user"]), column(&["password", "login_password"])) else { return Vec::new() };
    rows.filter_map(|row| {
        let site = site_of(&Url::parse(row.get(url)?).ok()?)?;
        let password = row.get(password).filter(|p| !p.is_empty())?;
        may_keep(&site).then(|| (site, row.get(user).cloned().unwrap_or_default(), password.clone()))
    }).collect()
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
    fn reads_what_other_browsers_write() {
        let found = read_csv("\u{feff}name,url,username,password,note\r\nA,https://a.example/login?x=1,ann,\"p,\"\"q\n\",\r\nB,http://b.example/,bob,x,\r\nC,android://c,cat,y,\nD,https://d.example,,z,");
        assert_eq!(found, [("https://a.example".into(), "ann".into(), "p,\"q\n".into()), ("https://d.example".to_owned(), String::new(), "z".to_owned())]);
        assert!(read_csv("hello\nworld").is_empty());
        assert!(read_csv("").is_empty());
    }
}
