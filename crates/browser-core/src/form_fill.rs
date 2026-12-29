//! Values explicitly entered in ordinary forms. Secrets are sealed by the host;
//! entries are scoped to an exact origin and a semantic field key.
use crate::{json_file, passwords::may_keep};
use serde::{Deserialize, Serialize};
use std::{io, path::{Path, PathBuf}};

#[derive(Debug, Deserialize)]
pub struct Value { pub key: String, pub value: String }

#[derive(Clone, Serialize, Deserialize)]
pub struct Entry { pub id: usize, pub site: String, pub key: String, pub sealed: String, pub used: u64 }

#[derive(Clone, Serialize, Deserialize)]
pub struct SavedAddress { pub id: usize, pub sealed: String }
/// Address suggestions cannot collide with ordinary per-site suggestion IDs.
pub const ADDRESS_ID: usize = 2_000_000;

pub fn valid_key(key: &str) -> bool {
    if ["name", "given-name", "family-name", "additional-name", "nickname", "username", "email", "tel", "organization", "street-address", "address-line1", "address-line2", "address-line3", "address-level1", "address-level2", "postal-code", "country", "country-name"].contains(&key) { return true; }
    let Some(name) = key.strip_prefix("field:") else { return false };
    !name.is_empty() && name.len() <= 80 && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        && !["pass", "secret", "token", "otp", "code", "card", "credit", "cvv", "cvc", "ssn", "search", "query", "captcha", "pin", "auth"].iter().any(|part| name.contains(part))
}

pub struct Forms { path: PathBuf, entries: Vec<Entry>, address_path: PathBuf, addresses: Vec<SavedAddress> }
impl Forms {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("form-fill.json");
        let mut entries: Vec<Entry> = json_file::load(&path)?;
        entries.retain(|e| may_keep(&e.site) && valid_key(&e.key));
        entries.truncate(2000);
        let address_path = dir.join("addresses.json");
        let mut addresses: Vec<SavedAddress> = json_file::load(&address_path)?;
        addresses.truncate(500);
        Ok(Self {path, entries, address_path, addresses})
    }
    pub fn addresses(&self) -> &[SavedAddress] { &self.addresses }
    pub fn bring_addresses(&mut self, sealed: Vec<String>) -> io::Result<Vec<usize>> {
        let mut id = self.addresses.iter().map(|a| a.id).max().unwrap_or(ADDRESS_ID - 1).max(ADDRESS_ID - 1);
        let mut added = Vec::new();
        for sealed in sealed.into_iter().take(500usize.saturating_sub(self.addresses.len())) {
            id = id.checked_add(1).ok_or_else(|| io::Error::other("Too many saved addresses"))?;
            self.addresses.push(SavedAddress {id, sealed}); added.push(id);
        }
        if !added.is_empty() { json_file::save(&self.address_path, &self.addresses)?; }
        Ok(added)
    }
    pub fn remove_addresses(&mut self, ids: &[usize]) -> io::Result<()> {
        self.addresses.retain(|a| !ids.contains(&a.id)); json_file::save(&self.address_path, &self.addresses)
    }
    pub fn of(&self, site: &str, key: &str) -> Vec<&Entry> {
        let mut found: Vec<_> = self.entries.iter().filter(|e| e.site == site && e.key == key).collect();
        found.sort_by_key(|e| std::cmp::Reverse(e.used)); found.truncate(24); found
    }
    pub fn get(&self, id: usize) -> Option<&Entry> { self.entries.iter().find(|e| e.id == id) }
    pub fn put(&mut self, site: &str, key: &str, previous: Option<usize>, sealed: String, now: u64) -> io::Result<()> {
        if !may_keep(site) || !valid_key(key) { return Ok(()) }
        if let Some(e) = self.entries.iter_mut().find(|e| Some(e.id) == previous && e.site == site && e.key == key) {
            e.used = now;
        } else {
            let id = self.entries.iter().map(|e| e.id).max().unwrap_or(0).saturating_add(1);
            self.entries.push(Entry {id, site: site.into(), key: key.into(), sealed, used: now});
        }
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.used));
        let mut count = 0;
        self.entries.retain(|e| { if e.site == site && e.key == key {count += 1; count <= 24} else {true} });
        self.entries.truncate(2000);
        json_file::save(&self.path, &self.entries)
    }
    pub fn remove(&mut self, id: usize) -> io::Result<()> { self.entries.retain(|e| e.id != id); json_file::save(&self.path, &self.entries) }
    pub fn clear(&mut self) -> io::Result<()> { self.entries.clear(); self.addresses.clear(); json_file::save(&self.address_path, &self.addresses)?; json_file::save(&self.path, &self.entries) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_persistent_and_bounded() {
        let dir = tempfile::tempdir().unwrap(); let mut forms = Forms::open(dir.path()).unwrap();
        for i in 0..30 { forms.put("https://a.test", "email", None, format!("sealed-{i}"), i).unwrap(); }
        forms.put("https://a.test", "field:password", None, "secret".into(), 40).unwrap();
        forms.put("http://insecure.test", "email", None, "secret".into(), 40).unwrap();
        let mut forms = Forms::open(dir.path()).unwrap();
        assert_eq!(forms.of("https://a.test", "email").len(), 24);
        assert_eq!(forms.of("https://a.test", "email")[0].sealed, "sealed-29");
        assert!(forms.of("https://b.test", "email").is_empty());
        assert!(forms.of("https://a.test", "name").is_empty());
        assert_eq!(forms.entries.len(), 24);
        forms.clear().unwrap(); assert!(Forms::open(dir.path()).unwrap().entries.is_empty());
    }
}
