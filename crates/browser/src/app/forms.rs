//! Dust's own form suggestions. The engine's general autofill UI stays disabled.
use super::*;
use crate::{guard, seal};
use browser_core::{form_fill::{Value, valid_key}, passwords::may_keep, site_rules::site_of};

impl App {
    pub(super) fn dismiss_fields(&mut self, tab: TabId) {
        if self.popup.open().is_some_and(|p| match &p.kind {
            Kind::Accounts {tab:t,..} | Kind::FormFill {tab:t,..} | Kind::SavePassword {tab:t,..} => *t == tab,
            _ => false,
        }) { self.popup.close(); }
    }
    fn may_fill_form(&mut self, tab: TabId, site: &str) -> bool {
        self.settings.autofill() && may_keep(site)
            && self.window_of(tab).is_some_and(|w| !w.private && w.active == tab)
            && self.find_tab(tab).is_some_and(|t| t.is_web() && t.committed.as_ref().and_then(site_of).as_deref() == Some(site))
    }
    pub(super) fn form_values(&mut self, tab: TabId, site: &str, values: Vec<Value>) {
        if !self.may_fill_form(tab, site) { return }
        for Value {key, value} in values.into_iter().take(30) {
            let value = value.trim();
            if !valid_key(&key) || value.chars().count() > 500 || value.chars().count() < 2 { continue }
            let previous = self.forms.of(site, &key).into_iter().find(|e| seal::open(&e.sealed).as_deref() == Some(value)).map(|e| e.id);
            if let Some(sealed) = seal::seal(value) {
                let result = self.forms.put(site, &key, previous, sealed, site::now()); self.check(result);
            }
        }
    }
    pub(super) fn form_field(&mut self, tab: TabId, context: i64, site: String, key: String, query: String, [x,y,width,height]: [i32;4]) {
        if !valid_key(&key) || !self.may_fill_form(tab, &site) { return }
        let query = query.to_lowercase();
        let mut rows: Vec<_> = self.forms.of(&site, &key).into_iter().filter_map(|e| {
            let value = seal::open(&e.sealed)?;
            (query.is_empty() || value.to_lowercase().starts_with(&query)).then(|| json!({"id":e.id,"value":value}))
        }).take(8).collect();
        let mut values: HashSet<String> = rows.iter().filter_map(|r| r["value"].as_str().map(str::to_owned)).collect();
        for address in self.forms.addresses() {
            let Some(value) = self.address_value(address.id, &key) else { continue };
            if rows.len() < 8 && (query.is_empty() || value.to_lowercase().starts_with(&query)) && values.insert(value.clone()) {
                rows.push(json!({"id":address.id,"value":value,"address":true}));
            }
        }
        if rows.is_empty() { self.field_left(); return }
        let Some(w) = self.window_of(tab) else { return };
        let (from, top) = w.last_layout.map_or((0,0), |(_,r,..)| (r.left,r.top));
        let id = w.id;
        let content = json!({"type":"form_fill","rows":rows,"width":width,"host":Url::parse(&site).map(|u| display_host(&u)).unwrap_or_default()});
        self.open_popup(id, Anchor{x:x+from,y:y+height+top+4,side:Side::Left}, Kind::FormFill{tab,context,site,key},content);
    }
    pub(super) fn form_chosen(&mut self, tab: TabId, context: i64, site: &str, key: &str, id: usize) {
        if !self.may_fill_form(tab, site) { return }
        if id >= browser_core::form_fill::ADDRESS_ID {
            let Some(value) = self.address_value(id, key) else { return };
            if let Some(core) = self.find_tab(tab).and_then(|t| t.core.clone()) { let _ = guard::answer(&core, context, "dustFormFill", &[site,key,&value]); }
            return;
        }
        let Some(e) = self.forms.get(id).filter(|e| e.site == site && e.key == key).cloned() else { return };
        let Some(value) = seal::open(&e.sealed) else { return };
        if let Some(core) = self.find_tab(tab).and_then(|t| t.core.clone()) {
            if guard::answer(&core, context, "dustFormFill", &[site,key,&value]).is_ok() {
                let result = self.forms.put(site,key,Some(id),e.sealed,site::now());self.check(result);
            }
        }
    }
    pub(super) fn form_remove(&mut self, turn: usize, id: usize) {
        let Some(Kind::FormFill {site,key,..}) = self.popup.current(turn).map(|p| &p.kind) else { return };
        if id >= browser_core::form_fill::ADDRESS_ID {
            if self.address_value(id, key).is_some() { let result = self.forms.remove_addresses(&[id]); self.check(result); self.popup.close(); }
            return;
        }
        if self.forms.get(id).is_none_or(|e| e.site != *site || e.key != *key) { return }
        let result = self.forms.remove(id);self.check(result);self.popup.close();
    }

    fn address_value(&self, id: usize, key: &str) -> Option<String> {
        if !browser_core::migration::ADDRESS_FIELDS.contains(&key) { return None }
        let opened = seal::open(&self.forms.addresses().iter().find(|a| a.id == id)?.sealed)?;
        let data: browser_core::migration::Address = serde_json::from_str(&opened).ok()?;
        browser_core::migration::clean_address(data)?.get(key).cloned()
    }
}
