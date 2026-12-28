//! Fields and forms: what is in them, who belongs to whom, and what is sent.
//!
//! What someone typed or ticked is kept beside the attributes, which only say how a field
//! starts out. Styles, layout and scripts all ask here.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::rc::Rc;

use crate::{Document, NodeId};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Changed {
    value: Option<String>,
    /// Of an `<option>`: whether it is selected.
    checked: Option<bool>,
    files: Vec<FormFile>,
}

/// A file in a field.
#[derive(Clone, Debug, PartialEq)]
pub struct FormFile {
    /// Given by whoever put it there.
    pub id: u64,
    pub name: String,
    pub content_type: String,
    pub size: u64,
    /// In milliseconds since 1970.
    pub modified: f64,
    pub source: FileSource,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FileSource {
    Disk(PathBuf),
    Memory(Rc<[u8]>),
}

impl FormFile {
    /// Reads part of it. A file that has another size by now is another file.
    pub fn read(&self, from: u64, to: u64) -> io::Result<Vec<u8>> {
        let (to, from) = (to.min(self.size), from.min(to).min(self.size));
        match &self.source {
            FileSource::Memory(all) => Ok(all[from as usize..to as usize].to_vec()),
            FileSource::Disk(path) => {
                let mut file = File::open(path)?;
                if file.metadata()?.len() != self.size {
                    return Err(io::Error::other(format!("\"{}\" was changed after it was chosen", self.name)));
                }
                file.seek(SeekFrom::Start(from))?;
                let mut out = vec![0; (to - from) as usize];
                file.read_exact(&mut out)?;
                Ok(out)
            }
        }
    }
}

/// A file as part of what is sent.
#[derive(Clone, Debug, PartialEq)]
pub struct FileEntry {
    /// Before which of the other entries it comes.
    pub at: usize,
    pub name: String,
    /// None for a field where nothing was chosen.
    pub file: Option<FormFile>,
}

pub(crate) type Changes = HashMap<NodeId, Changed>;

/// What kind of field an element is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    /// One line of text, also numbers, dates and the like.
    Text,
    Password,
    /// `<textarea>`
    Area,
    Checkbox,
    Radio,
    Submit,
    Reset,
    /// A button that does nothing by itself.
    Button,
    Select,
    Hidden,
    File,
    /// Things that are shown but can't be changed yet, such as sliders.
    Other,
}

impl Control {
    pub fn is_text(self) -> bool {
        matches!(self, Control::Text | Control::Password | Control::Area)
    }

    pub fn is_button(self) -> bool {
        matches!(self, Control::Submit | Control::Reset | Control::Button)
    }
}

/// How the entries of a form are written down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Url,
    Multipart,
    Plain,
}

/// Everything about sending a form.
#[derive(Clone, PartialEq, Debug)]
pub struct Submission {
    /// As it is written in the page; empty for the address of the page itself.
    pub action: String,
    pub post: bool,
    pub encoding: Encoding,
    /// In a view of its own.
    pub blank: bool,
    /// Where the answer is to be shown, as it is written in the page.
    pub target: String,
    pub entries: Vec<(String, String)>,
    pub files: Vec<FileEntry>,
}

/// Escapes text the way forms do: spaces become "+".
fn escape(text: &str, out: &mut String) {
    for &b in text.as_bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
}

/// `name=value&name=value`
pub fn encode_url<'a>(entries: impl IntoIterator<Item = (&'a str, &'a str)>) -> String {
    let mut out = String::new();
    for (name, value) in entries {
        if !out.is_empty() {
            out.push('&');
        }
        escape(&lines(name), &mut out);
        out.push('=');
        escape(&lines(value), &mut out);
    }
    out
}

/// With the line ends that forms are sent with.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n")
}

impl Submission {
    pub fn query(&self) -> String {
        encode_url(self.in_order().map(|e| match e {
            Ok((n, v)) => (n, v),
            Err(f) => (f.name.as_str(), f.file.as_ref().map_or("", |f| &f.name)),
        }))
    }

    /// Everything as it comes in the page.
    fn in_order(&self) -> impl Iterator<Item = Result<(&str, &str), &FileEntry>> {
        let at = |i: usize| self.files.iter().filter(move |f| f.at == i).map(Err);
        (0..=self.entries.len()).flat_map(move |i| at(i).chain(self.entries.get(i).map(|(n, v)| Ok((n.as_str(), v.as_str())))))
    }

    /// The body and its content type. Fails if a file can't be read.
    pub fn body(&self) -> io::Result<(String, Vec<u8>)> {
        Ok(match self.encoding {
            Encoding::Url => ("application/x-www-form-urlencoded".into(), self.query().into_bytes()),
            Encoding::Plain => {
                let line = |e: Result<(&str, &str), &FileEntry>| match e {
                    Ok((n, v)) => format!("{n}={}\r\n", lines(v)),
                    Err(f) => format!("{}={}\r\n", f.name, f.file.as_ref().map_or("", |f| &f.name)),
                };
                let text: String = self.in_order().map(line).collect();
                ("text/plain".into(), text.into_bytes())
            }
            Encoding::Multipart => {
                // A line between the parts that is in none of them.
                let mut files = Vec::new();
                for f in &self.files {
                    files.push(f.file.as_ref().map_or(Ok(Vec::new()), |f| f.read(0, f.size))?);
                }
                let mut boundary = String::from("----DustFormBoundary");
                let within = |all: &[u8], b: &str| all.windows(b.len()).any(|w| w == b.as_bytes());
                while self.entries.iter().any(|(n, v)| n.contains(&boundary) || v.contains(&boundary)) || files.iter().any(|f| within(f, &boundary)) {
                    boundary.push_str("7x");
                }
                let name = |n: &str| lines(n).replace("\r\n", "%0D%0A").replace('"', "%22");
                let mut body = Vec::new();
                let mut files = files.into_iter();
                for entry in self.in_order() {
                    match entry {
                        Ok((n, v)) => body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n", name(n), lines(v)).bytes()),
                        Err(f) => {
                            let (file, kind) = f.file.as_ref().map_or(("", ""), |f| (&f.name, &f.content_type));
                            let kind = if kind.is_empty() { "application/octet-stream" } else { kind };
                            body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: {kind}\r\n\r\n", name(&f.name), name(file)).bytes());
                            body.append(&mut files.next().unwrap_or_default());
                            body.extend(b"\r\n");
                        }
                    }
                }
                body.extend(format!("--{boundary}--\r\n").bytes());
                (format!("multipart/form-data; boundary={boundary}"), body)
            }
        })
    }
}

/// How an element that a page has defined takes part in forms and styles.
#[derive(Clone, Debug, Default)]
pub struct Internals {
    /// Whether it is a field of its form.
    pub field: bool,
    /// What is sent; without a name, under that of the element.
    pub entries: Vec<(Option<String>, String)>,
    pub invalid: bool,
    /// For `:state()`.
    pub states: Vec<String>,
}

impl Document {
    pub fn control(&self, node: NodeId) -> Option<Control> {
        let element = self.element(node)?;
        let kind = || element.attr("type").unwrap_or("").trim().to_ascii_lowercase();
        Some(match element.name.as_str() {
            "textarea" => Control::Area,
            "select" => Control::Select,
            "button" => match kind().as_str() {
                "reset" => Control::Reset,
                "button" => Control::Button,
                _ => Control::Submit,
            },
            "input" => match kind().as_str() {
                "password" => Control::Password,
                "checkbox" => Control::Checkbox,
                "radio" => Control::Radio,
                "submit" | "image" => Control::Submit,
                "reset" => Control::Reset,
                "button" => Control::Button,
                "hidden" => Control::Hidden,
                "file" => Control::File,
                "range" | "color" => Control::Other,
                _ => Control::Text,
            },
            _ => return None,
        })
    }

    /// What is in a field, or what an option stands for.
    pub fn value(&self, node: NodeId) -> String {
        if self.control(node) == Some(Control::File) {
            // Nobody is told where the file is.
            return self.files(node).first().map_or(String::new(), |f| format!("C:\\fakepath\\{}", f.name));
        }
        if let Some(value) = self.changes.get(&node).and_then(|c| c.value.clone()) {
            return value;
        }
        let attr = self.attr(node, "value");
        match self.name(node) {
            "textarea" => self.text_content(node).replace("\r\n", "\n"),
            "select" => self.selected_options(node).first().map_or(String::new(), |&o| self.value(o)),
            "option" => attr.map_or_else(|| self.option_text(node), str::to_string),
            "input" if attr.is_none() && matches!(self.control(node), Some(Control::Checkbox | Control::Radio)) => "on".into(),
            "input" => attr.unwrap_or("").replace(['\n', '\r'], ""),
            _ => attr.unwrap_or("").to_string(),
        }
    }

    /// The files that were chosen for a field.
    pub fn files(&self, node: NodeId) -> &[FormFile] {
        self.changes.get(&node).map_or(&[], |c| &c.files)
    }

    pub fn set_files(&mut self, node: NodeId, files: Vec<FormFile>) {
        self.changes.entry(node).or_default().files = files;
    }

    pub fn set_value(&mut self, node: NodeId, value: &str) {
        if self.control(node) == Some(Control::File) {
            // Pages can take files out, but not name any.
            if value.is_empty() {
                self.set_files(node, Vec::new());
            }
            return;
        }
        let value = match self.name(node) {
            "select" => {
                let option = self.options(node).into_iter().find(|&o| self.value(o) == value);
                self.options(node).into_iter().for_each(|o| self.changes.entry(o).or_default().checked = Some(false));
                if let Some(option) = option {
                    self.set_checked(option, true);
                }
                return;
            }
            "textarea" => value.replace("\r\n", "\n").replace('\r', "\n"),
            "input" if self.control(node).is_some_and(Control::is_text) => value.replace(['\n', '\r'], ""),
            _ => value.to_string(),
        };
        self.changes.entry(node).or_default().value = Some(value);
    }

    /// Whether someone typed something, or a script set it.
    pub fn is_value_changed(&self, node: NodeId) -> bool {
        self.changes.get(&node).is_some_and(|c| c.value.is_some())
    }

    /// The value with one character for each of its own: dots for a password, and spaces for
    /// what has no width of its own.
    pub fn shown_value(&self, node: NodeId) -> String {
        let value = self.value(node);
        if self.control(node) == Some(Control::Password) {
            return "•".repeat(value.chars().count());
        }
        let plain = |c: char| match c {
            '\t' => '\u{2003}',
            '\u{200b}' | '\u{ad}' | '\u{c}' | '\r' => '\u{2060}',
            c => c,
        };
        value.chars().map(plain).collect()
    }

    /// Whether a box is ticked, or an option selected.
    pub fn is_checked(&self, node: NodeId) -> bool {
        if self.name(node) == "option" {
            return match self.select_of(node) {
                Some(select) => self.selected_options(select).contains(&node),
                None => self.marked(node),
            };
        }
        self.changes.get(&node).and_then(|c| c.checked).unwrap_or_else(|| self.attr(node, "checked").is_some())
    }

    fn marked(&self, option: NodeId) -> bool {
        self.changes.get(&option).and_then(|c| c.checked).unwrap_or_else(|| self.attr(option, "selected").is_some())
    }

    /// Ticks or selects something, and gives up what can't be on at the same time.
    pub fn set_checked(&mut self, node: NodeId, checked: bool) {
        let rivals = match self.name(node) {
            "option" if checked => self.select_of(node).filter(|&s| self.attr(s, "multiple").is_none()).map_or(Vec::new(), |s| self.options(s)),
            "input" if checked && self.control(node) == Some(Control::Radio) => self.radio_group(node),
            _ => Vec::new(),
        };
        for rival in rivals.into_iter().filter(|&r| r != node) {
            self.changes.entry(rival).or_default().checked = Some(false);
        }
        self.changes.entry(node).or_default().checked = Some(checked);
    }

    /// The radio buttons of which only one can be on, in their order, with this one.
    pub fn radio_group(&self, node: NodeId) -> Vec<NodeId> {
        let name = self.attr(node, "name").filter(|n| !n.is_empty());
        let Some(name) = name else { return vec![node] };
        let form = self.form_of(node);
        let same = |&n: &NodeId| self.control(n) == Some(Control::Radio) && self.attr(n, "name") == Some(name) && self.form_of(n) == form;
        self.descendants(self.root_of(node)).filter(same).collect()
    }

    pub fn options(&self, select: NodeId) -> Vec<NodeId> {
        self.descendants(select).filter(|&n| self.name(n) == "option").collect()
    }

    pub fn option_text(&self, option: NodeId) -> String {
        self.text_content(option).split_ascii_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// What a menu shows for an option.
    pub fn option_label(&self, option: NodeId) -> String {
        self.attr(option, "label").filter(|l| !l.is_empty()).map_or_else(|| self.option_text(option), str::to_string)
    }

    fn select_of(&self, option: NodeId) -> Option<NodeId> {
        self.ancestors(option).take(4).find(|&n| self.name(n) == "select")
    }

    /// Whether a select shows all its options at once.
    pub fn is_list(&self, select: NodeId) -> bool {
        self.attr(select, "multiple").is_some() || self.attr(select, "size").and_then(|s| s.trim().parse::<u32>().ok()).is_some_and(|s| s > 1)
    }

    pub fn selected_options(&self, select: NodeId) -> Vec<NodeId> {
        let options = self.options(select);
        let mut chosen: Vec<NodeId> = options.iter().copied().filter(|&o| self.marked(o)).collect();
        if self.attr(select, "multiple").is_none() {
            // Of several, the last one counts; and one that opens always shows something.
            chosen = chosen.pop().into_iter().collect();
            let emptied = options.iter().any(|o| self.changes.get(o).is_some_and(|c| c.checked == Some(false)));
            if chosen.is_empty() && !self.is_list(select) && !emptied {
                chosen = options.into_iter().find(|&o| !self.is_disabled(o)).into_iter().collect();
            }
        }
        chosen
    }

    pub fn is_disabled(&self, node: NodeId) -> bool {
        if !matches!(self.name(node), "input" | "button" | "select" | "textarea" | "option" | "optgroup" | "fieldset") {
            return false;
        }
        let option = self.name(node) == "option";
        self.attr(node, "disabled").is_some()
            || self.ancestors(node).skip(1).any(|n| match self.name(n) {
                "fieldset" => self.attr(n, "disabled").is_some(),
                "optgroup" | "select" => option && self.attr(n, "disabled").is_some(),
                _ => false,
            })
    }

    /// Whether someone may type in it.
    pub fn is_editable(&self, node: NodeId) -> bool {
        self.control(node).is_some_and(Control::is_text) && !self.is_disabled(node) && self.attr(node, "readonly").is_none()
    }

    /// Whether the keyboard can go there.
    pub fn is_focusable(&self, node: NodeId) -> bool {
        let Some(element) = self.element(node) else { return false };
        let known = match element.name.as_str() {
            "a" | "area" => element.attr("href").is_some(),
            "summary" | "iframe" => true,
            "input" | "button" | "select" | "textarea" => return !self.is_disabled(node) && self.control(node) != Some(Control::Hidden),
            _ => element.attr("contenteditable").is_some_and(|c| c != "false"),
        };
        known || element.attr("tabindex").is_some_and(|t| t.trim().parse::<i32>().is_ok())
    }

    /// The element with this id in the same tree.
    fn by_id_near(&self, node: NodeId, id: &str) -> Option<NodeId> {
        self.descendants(self.root_of(node)).find(|&n| self.attr(n, "id") == Some(id))
    }

    pub fn form_of(&self, control: NodeId) -> Option<NodeId> {
        match self.attr(control, "form") {
            Some(id) => self.by_id_near(control, id).filter(|&n| self.name(n) == "form"),
            None => self.ancestors(control).skip(1).find(|&n| self.name(n) == "form"),
        }
    }

    /// What an element of the page's own says about itself.
    pub fn internals(&mut self, node: NodeId) -> &mut Internals {
        self.changed();
        self.touch(crate::dom::Touch::Other(node));
        self.internals.entry(node).or_default()
    }

    pub fn has_state(&self, node: NodeId, state: &str) -> bool {
        self.internals.get(&node).is_some_and(|i| i.states.iter().any(|s| s == state))
    }

    /// The fields and buttons of a form.
    pub fn controls(&self, form: NodeId) -> Vec<NodeId> {
        self.descendants(self.root_of(form)).filter(|&n| (self.control(n).is_some() || self.internals.get(&n).is_some_and(|i| i.field)) && self.form_of(n) == Some(form)).collect()
    }

    /// The field or button that a `<label>` is for.
    pub fn labelled(&self, label: NodeId) -> Option<NodeId> {
        match self.attr(label, "for") {
            Some(id) => self.by_id_near(label, id).filter(|&n| self.control(n).is_some()),
            None => self.descendants(label).find(|&n| self.control(n).is_some_and(|c| c != Control::Hidden)),
        }
    }

    /// Puts all fields back to how they were at first.
    pub fn reset(&mut self, form: NodeId) {
        for control in self.controls(form) {
            self.changes.remove(&control);
            for option in self.options(control) {
                self.changes.remove(&option);
            }
        }
    }

    /// What is sent, in the order of the page.
    pub fn entries(&self, form: NodeId, by: Option<NodeId>) -> (Vec<(String, String)>, Vec<FileEntry>) {
        let (mut entries, mut files) = (Vec::new(), Vec::new());
        for node in self.controls(form) {
            let name = self.attr(node, "name").unwrap_or("").to_string();
            if self.is_disabled(node) || self.internals.contains_key(&node) && self.attr(node, "disabled").is_some() || self.ancestors(node).any(|n| self.name(n) == "datalist") {
                continue;
            }
            if let Some(own) = self.internals.get(&node) {
                let named = |(k, v): &(Option<String>, String)| (k.clone().unwrap_or_else(|| name.clone()), v.clone());
                entries.extend(own.entries.iter().map(named).filter(|e| !e.0.is_empty()));
                continue;
            }
            let Some(control) = self.control(node) else { continue };
            if control == Control::Submit && by == Some(node) && self.attr(node, "type").is_some_and(|t| t.eq_ignore_ascii_case("image")) {
                let dot = if name.is_empty() { "" } else { "." };
                entries.extend(["x", "y"].map(|c| (format!("{name}{dot}{c}"), "0".to_string())));
                continue;
            }
            if name.is_empty() {
                continue;
            }
            match control {
                Control::Checkbox | Control::Radio if !self.is_checked(node) => {}
                Control::Submit | Control::Reset | Control::Button if by != Some(node) => {}
                Control::Select => {
                    let chosen = self.selected_options(node).into_iter().filter(|&o| !self.is_disabled(o));
                    entries.extend(chosen.map(|o| (name.clone(), self.value(o))));
                }
                Control::File => {
                    let (at, chosen) = (entries.len(), self.files(node));
                    if chosen.is_empty() {
                        files.push(FileEntry { at, name, file: None });
                    } else {
                        files.extend(chosen.iter().map(|f| FileEntry { at, name: name.clone(), file: Some(f.clone()) }));
                    }
                }
                _ => entries.push((name, self.value(node))),
            }
        }
        (entries, files)
    }

    /// What sending a form means. `by` is the button that was pressed.
    pub fn submission(&self, form: NodeId, by: Option<NodeId>) -> Submission {
        // The button has the last word.
        let attr = |own: &str, name: &str| by.and_then(|b| self.attr(b, own)).or_else(|| self.attr(form, name)).unwrap_or("").trim().to_string();
        let (entries, files) = self.entries(form, by);
        Submission {
            action: attr("formaction", "action"),
            post: attr("formmethod", "method").eq_ignore_ascii_case("post"),
            encoding: match attr("formenctype", "enctype").to_ascii_lowercase().as_str() {
                "multipart/form-data" => Encoding::Multipart,
                "text/plain" => Encoding::Plain,
                _ => Encoding::Url,
            },
            blank: attr("formtarget", "target").eq_ignore_ascii_case("_blank"),
            target: attr("formtarget", "target"),
            entries,
            files,
        }
    }

    /// The first field that keeps a form from being sent.
    pub fn first_invalid(&self, form: NodeId, by: Option<NodeId>) -> Option<NodeId> {
        if self.attr(form, "novalidate").is_some() || by.is_some_and(|b| self.attr(b, "formnovalidate").is_some()) {
            return None;
        }
        self.controls(form).into_iter().find(|&n| !self.is_valid(n))
    }

    pub fn is_valid(&self, node: NodeId) -> bool {
        if let Some(own) = self.internals.get(&node) {
            return !own.invalid || self.attr(node, "disabled").is_some();
        }
        let Some(control) = self.control(node) else { return true };
        if self.is_disabled(node) || self.attr(node, "readonly").is_some() || control == Control::Hidden || control.is_button() {
            return true;
        }
        let required = self.attr(node, "required").is_some();
        match control {
            Control::Checkbox => !required || self.is_checked(node),
            Control::Radio => !required || self.radio_group(node).iter().any(|&r| self.is_checked(r)),
            Control::File => !required || !self.files(node).is_empty(),
            Control::Other => true,
            _ => {
                let value = self.value(node);
                if value.is_empty() {
                    return !required;
                }
                match self.attr(node, "type").unwrap_or("").to_ascii_lowercase().as_str() {
                    "email" => value.trim().split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !value.trim().contains(char::is_whitespace)),
                    "number" => value.trim().parse::<f64>().is_ok(),
                    "url" => value.trim().contains(':'),
                    _ => true,
                }
            }
        }
    }

    /// The most characters that can be typed.
    pub fn max_length(&self, node: NodeId) -> usize {
        self.attr(node, "maxlength").and_then(|m| m.trim().parse().ok()).unwrap_or(usize::MAX)
    }

    /// The element that the keyboard goes to.
    pub fn focus(&self) -> Option<NodeId> {
        self.focus
    }

    /// `shows` when it got there by the keyboard, so that it has to be seen where it is.
    pub fn set_focus(&mut self, node: Option<NodeId>, shows: bool) {
        self.focus = node;
        self.focus_shows = shows;
    }

    pub fn focus_shows(&self) -> bool {
        self.focus_shows || self.focus.and_then(|n| self.control(n)).is_some_and(Control::is_text)
    }
}
