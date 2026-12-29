//! Portable, non-secret browser data. Source scripts are parsed as data, never run.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    pub theme: Option<String>,
    pub search: Option<String>,
    pub restore_tabs: Option<bool>,
    pub zoom: Option<u32>,
    pub bookmarks_bar: Option<bool>,
}

impl Preferences {
    pub fn count(&self) -> usize {
        [self.theme.is_some(), self.search.is_some(), self.restore_tabs.is_some(), self.zoom.is_some(), self.bookmarks_bar.is_some()].into_iter().filter(|b| *b).count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change { pub key: String, pub before: Value, pub after: Value }

/// Only ordinary contact fields, never payment or authentication fields.
pub type Address = BTreeMap<String, String>;
pub const ADDRESS_FIELDS: [&str; 17] = ["name", "given-name", "additional-name", "family-name", "organization", "street-address", "address-line1", "address-line2", "address-level1", "address-level2", "postal-code", "country", "country-name", "email", "tel", "nickname", "address-line3"];

pub fn clean_address(mut fields: Address) -> Option<Address> {
    fields.retain(|key, value| ADDRESS_FIELDS.contains(&key.as_str()) && !value.trim().is_empty() && value.chars().count() <= 500 && !value.contains('\0'));
    for value in fields.values_mut() { *value = value.trim().to_owned(); }
    if !fields.contains_key("name") {
        let name = ["given-name", "additional-name", "family-name"].iter().filter_map(|k| fields.get(*k)).cloned().collect::<Vec<_>>().join(" ");
        if !name.is_empty() { fields.insert("name".into(), name); }
    }
    if let Some(street) = fields.get("street-address").cloned() {
        let mut lines = street.lines();
        for key in ["address-line1", "address-line2", "address-line3"] {
            if let Some(line) = lines.next() { fields.entry(key.into()).or_insert_with(|| line.to_owned()); }
        }
    } else {
        let street = ["address-line1", "address-line2", "address-line3"].iter().filter_map(|k| fields.get(*k)).cloned().collect::<Vec<_>>().join("\n");
        if !street.is_empty() { fields.insert("street-address".into(), street); }
    }
    (!fields.is_empty()).then_some(fields)
}

pub fn chromium_addresses(tokens: Vec<(String, String, i64)>) -> Vec<Address> {
    let mut all = BTreeMap::<String, Address>::new();
    for (guid, value, kind) in tokens.into_iter().take(8000) {
        let key = match kind { 3 => "given-name", 5 => "family-name", 7 => "name", 9 => "email", 14 => "tel", 30 => "address-line1", 31 => "address-line2", 33 => "address-level2", 34 => "address-level1", 35 => "postal-code", 36 => "country", 60 => "organization", 77 => "street-address", 83 => "address-line3", _ => continue };
        if guid.len() <= 100 && (all.len() < 500 || all.contains_key(&guid)) { all.entry(guid).or_default().insert(key.into(), value); }
    }
    all.into_values().filter_map(clean_address).collect()
}

pub fn firefox_addresses(text: &str) -> Vec<Address> {
    let Ok(data) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    data["addresses"].as_array().into_iter().flatten().take(500).filter_map(|v| {
        clean_address(ADDRESS_FIELDS.iter().filter_map(|key| Some((key.to_string(), v[*key].as_str()?.to_owned()))).collect())
    }).collect()
}

/// Map known search engines only; do not copy arbitrary templates, scripts or tracking parameters.
fn search(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() { return None }
    let prefix = match u.host_str()? {
        "www.google.com" | "google.com" => "https://www.google.com/search?q=",
        "www.bing.com" | "bing.com" => "https://www.bing.com/search?q=",
        "duckduckgo.com" | "www.duckduckgo.com" => "https://duckduckgo.com/?q=",
        "search.brave.com" => "https://search.brave.com/search?q=",
        _ => return None,
    };
    Some(prefix.into())
}

pub fn chromium_preferences(text: &str) -> Preferences {
    let Ok(p) = serde_json::from_str::<Value>(text) else { return Preferences::default() };
    let theme = p.pointer("/browser/theme/color_scheme2").or_else(|| p.pointer("/browser/theme/color_scheme")).and_then(Value::as_u64).and_then(|v| match v { 0 => Some("system"), 1 => Some("light"), 2 => Some("dark"), _ => None }).map(str::to_owned);
    let search = p.pointer("/default_search_provider_data/template_url_data/url").or_else(|| p.pointer("/default_search_provider/search_url")).and_then(Value::as_str).and_then(search);
    let restore_tabs = p.pointer("/session/restore_on_startup").and_then(Value::as_u64).and_then(|n| match n { 1 => Some(true), 4 | 5 => Some(false), _ => None });
    let zoom = p["partition"]["default_zoom_level"].as_f64().filter(|n| n.is_finite() && (-4.0..=8.0).contains(n)).map(|n| (1.2f64.powf(n) * 100.0).round() as u32).filter(|n| (50..=300).contains(n));
    Preferences { theme, search, restore_tabs, zoom, bookmarks_bar: p["bookmark_bar"]["show_on_all_tabs"].as_bool() }
}

pub fn firefox_preferences(text: &str) -> Preferences {
    let mut p = BTreeMap::<String, Value>::new();
    for line in text.lines().take(20000) {
        let Some(body) = line.trim().strip_prefix("user_pref(").and_then(|v| v.strip_suffix(");")) else { continue };
        let Some((key, value)) = body.split_once(',') else { continue };
        if let (Ok(key), Ok(value)) = (serde_json::from_str::<String>(key.trim()), serde_json::from_str::<Value>(value.trim())) { p.insert(key, value); }
    }
    let theme = p.get("ui.systemUsesDarkTheme").and_then(Value::as_u64).and_then(|v| match v { 0 => Some("light"), 1 => Some("dark"), _ => None }).map(str::to_owned);
    let restore_tabs = p.get("browser.startup.page").and_then(Value::as_u64).and_then(|n| match n { 3 => Some(true), 0 | 1 => Some(false), _ => None });
    let bookmarks_bar = p.get("browser.toolbars.bookmarks.visibility").and_then(Value::as_str).and_then(|s| match s { "always" => Some(true), "never" => Some(false), _ => None });
    Preferences { theme, restore_tabs, bookmarks_bar, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_only_portable_settings_and_never_executes_source_scripts() {
        let p = chromium_preferences(r#"{"browser":{"theme":{"color_scheme2":2}},"bookmark_bar":{"show_on_all_tabs":false},"partition":{"default_zoom_level":1},"session":{"restore_on_startup":1},"default_search_provider_data":{"template_url_data":{"url":"https://www.bing.com/search?q={searchTerms}&track=private"}},"safebrowsing":{"enabled":false}}"#);
        assert_eq!(p.count(), 5); assert_eq!(p.zoom, Some(120)); assert_eq!(p.search.as_deref(), Some("https://www.bing.com/search?q="));
        assert_eq!(firefox_preferences("user_pref(\"browser.startup.page\", 3);\nuser_pref(\"browser.toolbars.bookmarks.visibility\", \"never\");\nthrow Error('never run');").count(), 2);
        assert_eq!(chromium_preferences(r#"{"default_search_provider":{"search_url":"javascript:alert(1)"}}"#).count(), 0);
    }
    #[test]
    fn addresses_keep_contact_fields_and_never_take_payment_or_password_fields() {
        let a = firefox_addresses(r#"{"addresses":[{"name":" Ann ","street-address":"Road 1\nFlat 2","email":"ann@example.test","country":"GB","password":"secret","cc-number":"123"}],"creditCards":[{"cc-number":"456"}]}"#);
        assert_eq!(a.len(), 1); assert_eq!(a[0]["name"], "Ann"); assert_eq!(a[0]["address-line2"], "Flat 2"); assert!(!a[0].contains_key("password"));
        let b = chromium_addresses(vec![("one".into(), "Ann".into(), 3), ("one".into(), "Smith".into(), 5), ("one".into(), "card".into(), 51)]);
        assert_eq!(b.len(), 1); assert_eq!(b[0]["name"], "Ann Smith"); assert_eq!(b[0].len(), 3);
    }
    #[test]
    fn imported_settings_keep_custom_choices_and_undo_only_unchanged_values() {
        use crate::stores::{SettingsStore, Theme};
        let dir = tempfile::tempdir().unwrap();
        let mut settings = SettingsStore::open(dir.path()).unwrap();
        settings.set_search_prefix("https://duckduckgo.com/?q=").unwrap();
        let incoming = Preferences { theme: Some("dark".into()), search: Some("https://www.bing.com/search?q=".into()), restore_tabs: Some(false), ..Default::default() };
        let (changes, skipped) = settings.bring_preferences(&incoming).unwrap();
        assert_eq!((changes.len(), skipped), (2, 1)); assert_eq!(settings.search_prefix(), "https://duckduckgo.com/?q=");
        settings.set_theme(Theme::Light).unwrap();
        settings.undo_preferences(&changes).unwrap();
        let settings = SettingsStore::open(dir.path()).unwrap();
        assert_eq!(settings.theme(), Theme::Light); assert!(settings.restore_tabs());
    }
    #[test]
    fn saved_addresses_are_profile_local_bounded_and_removed_by_receipt() {
        use crate::form_fill::{Forms, ADDRESS_ID};
        let a = tempfile::tempdir().unwrap(); let b = tempfile::tempdir().unwrap();
        let mut forms = Forms::open(a.path()).unwrap();
        let first = forms.bring_addresses(vec!["protected-old".into()]).unwrap();
        let added = forms.bring_addresses(vec!["protected-new".into(); 600]).unwrap();
        assert!(first[0] >= ADDRESS_ID); assert_eq!(added.len(), 499); assert!(Forms::open(b.path()).unwrap().addresses().is_empty());
        forms.remove_addresses(&added).unwrap();
        assert_eq!(Forms::open(a.path()).unwrap().addresses().len(), 1);
        forms.clear().unwrap(); assert!(Forms::open(a.path()).unwrap().addresses().is_empty());
    }
}
