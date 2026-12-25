//! What Dust says, in the chosen language. The English text itself is the key of the list, so the code stays readable.

use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::{LazyLock, atomic::{AtomicU8, Ordering}}};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Ar,
    Es,
}

impl Language {
    const ALL: [Self; 3] = [Self::En, Self::Ar, Self::Es];

    pub fn code(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ar => "ar",
            Self::Es => "es",
        }
    }

    /// From a name such as "es" or "ar-EG".
    pub fn named(name: &str) -> Option<Self> {
        let name = name.split('-').next()?;
        Self::ALL.into_iter().find(|l| l.code().eq_ignore_ascii_case(name))
    }
}

const LIST: &str = include_str!("../words.txt");
static WORDS: LazyLock<HashMap<&str, [&str; 2]>> = LazyLock::new(|| lines().filter_map(|l| Some((l.first().copied()?, [*l.get(1)?, *l.get(2)?]))).collect());
static NOW: AtomicU8 = AtomicU8::new(0);

fn lines() -> impl Iterator<Item = Vec<&'static str>> {
    LIST.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(|l| l.split(" | ").map(str::trim).collect())
}

pub fn set(language: Language) {
    NOW.store(language as u8, Ordering::Relaxed);
}

pub fn now() -> Language {
    Language::ALL[usize::from(NOW.load(Ordering::Relaxed))]
}

/// The text in the chosen language, or as it is if the list doesn't have it. Keys after a tab stay.
pub fn tr(text: &str) -> String {
    translate(now(), text, &[])
}

/// The same for a text with values, which take the place of {0} and {1}. See `say!`.
pub fn fill(text: &str, values: &[String]) -> String {
    translate(now(), text, values)
}

/// `say!("{0} of {1}", received, total)`
#[macro_export]
macro_rules! say {
    ($text:expr, $($value:expr),+ $(,)?) => { $crate::words::fill($text, &[$($value.to_string()),+]) };
}

fn translate(language: Language, text: &str, values: &[String]) -> String {
    let (words, keys) = text.find('\t').map_or((text, ""), |at| text.split_at(at));
    let found = match language {
        Language::En => words,
        other => WORDS.get(words).map_or(words, |w| w[other as usize - 1]),
    };
    if values.is_empty() {
        return format!("{found}{keys}");
    }
    // Some words change with their number: a few, more, and two.
    let forms: Vec<&str> = found.split('^').collect();
    let mut rest = match (forms.as_slice(), values[0].parse::<u64>()) {
        ([_, _, two], Ok(2)) => two,
        ([few, ..], Ok(n)) if (3..=10).contains(&(n % 100)) => few,
        ([_, more, ..], _) => more,
        _ => found,
    };
    // In one pass, so that a value which looks like a hole itself stays as it is.
    let mut whole = String::with_capacity(rest.len() + 32);
    while let Some(at) = rest.find('{') {
        whole.push_str(&rest[..at]);
        rest = &rest[at..];
        let hole = rest.find('}').and_then(|end| Some((end, rest[1..end].trim_end_matches('~').parse::<usize>().ok()?)));
        match hole.and_then(|(end, n)| Some((end, values.get(n)?))) {
            Some((end, value)) => {
                whole.push_str(&if rest[..end].ends_with('~') { translate(language, value, &[]) } else { alone(language, value) });
                rest = &rest[end + 1..];
            }
            None => {
                whole.push('{');
                rest = &rest[1..];
            }
        }
    }
    whole + rest + keys
}

/// A name in other letters must not pull the Arabic words around it to its side.
fn alone(language: Language, value: &str) -> String {
    if language == Language::Ar && value.contains(|c: char| c.is_ascii_alphabetic()) { format!("\u{2068}{value}\u{2069}") } else { value.into() }
}

/// Whether this is the English text or what it is in one of the other languages.
pub fn means(english: &str, text: &str) -> bool {
    text == english || WORDS.get(english).is_some_and(|w| w.contains(&text))
}

/// The whole list for the interface: the English text and what it is in the chosen language.
pub fn list() -> HashMap<&'static str, &'static str> {
    match now() {
        Language::En => HashMap::new(),
        other => WORDS.iter().map(|(text, words)| (*text, words[other as usize - 1])).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, path::Path};

    fn holes(text: &str) -> BTreeSet<&str> {
        text.match_indices('{').filter_map(|(at, _)| text[at..].find('}').map(|end| &text[at..=at + end])).collect()
    }

    #[test]
    fn every_line_has_three_languages_with_the_same_values() {
        let mut seen = BTreeSet::new();
        for line in lines() {
            assert!(line.len() == 3 && line.iter().all(|w| !w.is_empty()), "{line:?}");
            assert!(seen.insert(line[0]), "twice: {}", line[0]);
            for form in line[1..].iter().flat_map(|w| w.split('^').take(2)) {
                assert_eq!(holes(line[0]), holes(form), "{form}");
            }
        }
    }

    #[test]
    fn puts_values_and_keys_in_their_place() {
        let say = |language, text: &str, values: &[&str]| translate(language, text, &values.iter().map(|v| v.to_string()).collect::<Vec<_>>());
        assert_eq!(say(Language::Es, "New tab\tCtrl+T", &[]), "Nueva pestaña\tCtrl+T");
        assert_eq!(say(Language::En, "{0} on {1}", &["{1}", "b"]), "{1} on b");
        assert_eq!(say(Language::Ar, "{0} minutes", &["5"]), "5 دقائق");
        assert_eq!(say(Language::Ar, "{0} minutes", &["25"]), "25 دقيقة");
        assert_eq!(say(Language::Ar, "{0} hours", &["2"]), "ساعتان");
        assert_eq!(say(Language::Es, "Search {0~}", &["the web"]), "Buscar en la web");
        assert_eq!(say(Language::Es, "Not in the list", &[]), "Not in the list");
        assert_eq!((Language::named("ar-EG"), Language::named("fr")), (Some(Language::Ar), None));
    }

    /// Every text that the code hands to the list must be in it.
    #[test]
    fn nothing_was_forgotten() {
        let mut missing = BTreeSet::new();
        let mut read = |folder: &Path, starts: &[&str]| for file in walk(folder) {
            // What only the tests say needs no translation.
            let code = fs::read_to_string(&file).unwrap();
            let code = code.split("#[cfg(test)]").next().unwrap_or_default();
            for start in starts {
                for (at, _) in code.match_indices(start) {
                    if at > 0 && code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') { continue }
                    let text = literal(&code[at + start.len()..]);
                    let plain = text.split('\t').next().unwrap_or_default();
                    let bare = plain.rfind(" (").filter(|_| plain.ends_with(')')).map_or(plain, |end| &plain[..end]);
                    if !plain.is_empty() && !WORDS.contains_key(plain) && !WORDS.contains_key(bare) {
                        missing.insert(format!("{}: {plain}", file.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        };
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        read(&here.join("../browser/ui"), &["tr(\""]);
        read(&here.join("../browser/src"), &["tr(\"", "say!(\"", "self.notice(window, \"", "self.notice(id, \"", "self.ask(hwnd, \""]);
        read(&here.join("src"), &["tr(\"", "say!(\"", "Err(\""]);
        assert!(missing.is_empty(), "{missing:#?}");
    }

    fn walk(folder: &Path) -> Vec<std::path::PathBuf> {
        fs::read_dir(folder).unwrap().flatten().flat_map(|e| if e.path().is_dir() { walk(&e.path()) } else { vec![e.path()] })
            .filter(|p| p.extension().is_some_and(|e| e == "rs" || e == "js") && !p.ends_with("words.rs")).collect()
    }

    fn literal(code: &str) -> String {
        let (mut text, mut chars) = (String::new(), code.chars());
        while let Some(c) = chars.next().filter(|c| *c != '"') {
            match (c, if c == '\\' { chars.next() } else { None }) {
                (_, Some('t')) => text.push('\t'),
                (_, Some('n')) => text.push('\n'),
                (_, Some('u')) => {
                    // \u{201c} here, and \u201c in the scripts.
                    let code: String = if chars.clone().next() == Some('{') { chars.by_ref().skip(1).take_while(|c| *c != '}').collect() } else { chars.by_ref().take(4).collect() };
                    text.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
                }
                (_, Some(other)) => text.push(other),
                (c, None) => text.push(c),
            }
        }
        text
    }
}
