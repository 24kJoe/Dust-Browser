//! Names of variables and properties as numbers, so that comparing them is quick.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::string::JsStr;

/// The key of a property: a string, a whole number, or a symbol.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub(crate) u32);

const INDEX: u32 = 1 << 30;
const SYMBOL: u32 = 1 << 31;

impl Key {
    pub(crate) const NONE: Key = Key(INDEX - 1);

    pub fn index(n: u32) -> Option<Key> {
        (n < INDEX).then_some(Key(n | INDEX))
    }

    pub fn as_index(self) -> Option<u32> {
        (self.0 & (INDEX | SYMBOL) == INDEX).then_some(self.0 & !INDEX)
    }

    pub fn is_symbol(self) -> bool {
        self.0 & SYMBOL != 0
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key({:x})", self.0)
    }
}

/// Numbers need no protection against anyone choosing them badly.
#[derive(Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        // The upper half is the well mixed one, and tables look at the lower.
        self.0.rotate_left(26)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

pub type QuickMap<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

pub(crate) struct Symbol {
    pub description: Option<JsStr>,
    /// The name of a private member (`#x`), which nothing else ever sees.
    pub private: bool,
    /// Made by `Symbol.for`.
    pub shared: bool,
}

static NUMBER: AtomicU32 = AtomicU32::new(1);

pub struct Names {
    texts: Vec<JsStr>,
    known: QuickMap<JsStr, u32>,
    /// Tells these names from those of other pages.
    number: u32,
    pub(crate) symbols: Vec<Symbol>,
}

macro_rules! names {
    ($($id:ident = $text:expr),* $(,)?; $($symbol:ident = $description:expr),* $(,)?) => {
        #[allow(non_upper_case_globals)]
        pub mod n {
            use super::Key;
            #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
            #[repr(u32)]
            enum At { $($id),* }
            $(pub const $id: Key = Key(At::$id as u32);)*
            #[allow(non_camel_case_types)]
            #[repr(u32)]
            enum Sym { $($symbol),* }
            $(pub const $symbol: Key = Key(Sym::$symbol as u32 | super::SYMBOL);)*
        }

        impl Default for Names {
            fn default() -> Self {
                let mut names = Self { texts: Vec::new(), known: QuickMap::default(), number: NUMBER.fetch_add(1, Ordering::Relaxed), symbols: Vec::new() };
                $(names.intern(&$text.into());)*
                $(names.symbol(Some($description.into()), false);)*
                names
            }
        }
    };
}

names! {
    empty = "", length = "length", prototype = "prototype", constructor = "constructor", name = "name", message = "message", stack = "stack",
    cause = "cause", errors = "errors", value = "value", done = "done", next = "next", return_ = "return", throw_ = "throw", get = "get", set = "set",
    enumerable = "enumerable", configurable = "configurable", writable = "writable", to_string = "toString", value_of = "valueOf", to_json = "toJSON",
    then = "then", index = "index", input = "input", groups = "groups", indices = "indices", last_index = "lastIndex", raw = "raw", callee = "callee",
    proto = "__proto__", default = "default", eval = "eval", arguments = "arguments", this = "%this", new_target = "%newtarget", func = "%func",
    anonymous = "anonymous", star = "*", async_ = "async", await_ = "await", break_ = "break", case = "case", catch = "catch", class = "class",
    const_ = "const", continue_ = "continue", debugger = "debugger", delete = "delete", do_ = "do", else_ = "else", enum_ = "enum", export = "export",
    extends = "extends", false_ = "false", finally = "finally", for_ = "for", function = "function", if_ = "if", import = "import", in_ = "in",
    instanceof = "instanceof", let_ = "let", new = "new", null = "null", of = "of", static_ = "static", super_ = "super", switch = "switch",
    this_ = "this", true_ = "true", try_ = "try", type_of = "typeof", undefined = "undefined", var = "var", void = "void", while_ = "while",
    with = "with", yield_ = "yield", as_ = "as", from = "from", meta = "meta", target = "target", accessor = "accessor", use_strict = "use strict",
    fields = "%fields", class_scope = "%class", source = "source", flags = "flags", exec = "exec", size = "size", has = "has", add = "add", object = "object",
    url = "url", resolve = "resolve", reject = "reject", promise = "promise", string = "string", number = "number", boolean = "boolean",
    symbol = "symbol", bigint = "bigint", key = "key", byte_length = "byteLength", global_this = "globalThis", construct = "construct",
    apply = "apply", define_property = "defineProperty", delete_property = "deleteProperty", get_own_property_descriptor = "getOwnPropertyDescriptor",
    get_prototype_of = "getPrototypeOf", is_extensible = "isExtensible", own_keys = "ownKeys", prevent_extensions = "preventExtensions",
    set_prototype_of = "setPrototypeOf", join = "join", is_concat = "concat", line = "lineNumber";
    sym_iterator = "Symbol.iterator", sym_async_iterator = "Symbol.asyncIterator", sym_has_instance = "Symbol.hasInstance",
    sym_to_primitive = "Symbol.toPrimitive", sym_to_string_tag = "Symbol.toStringTag", sym_species = "Symbol.species",
    sym_unscopables = "Symbol.unscopables", sym_concat = "Symbol.isConcatSpreadable", sym_match = "Symbol.match", sym_match_all = "Symbol.matchAll",
    sym_replace = "Symbol.replace", sym_search = "Symbol.search", sym_split = "Symbol.split",
}

impl Names {
    /// The key for a text. Whole numbers become indices.
    pub fn key(&mut self, text: &JsStr) -> Key {
        if let Some(key) = text.key_in(self.number) {
            return Key(key);
        }
        let key = text.as_index().and_then(Key::index).unwrap_or_else(|| self.intern(text));
        text.set_key(self.number, key.0);
        key
    }

    fn intern(&mut self, text: &JsStr) -> Key {
        if let Some(&at) = self.known.get(text) {
            return Key(at);
        }
        let at = self.texts.len() as u32;
        assert!(at < INDEX - 1, "too many names");
        self.texts.push(text.clone());
        self.known.insert(text.clone(), at);
        Key(at)
    }

    pub fn of(&mut self, text: &str) -> Key {
        self.key(&text.into())
    }

    pub fn symbol(&mut self, description: Option<JsStr>, private: bool) -> Key {
        self.symbols.push(Symbol { description, private, shared: false });
        Key((self.symbols.len() - 1) as u32 | SYMBOL)
    }

    pub(crate) fn symbol_info(&self, key: Key) -> &Symbol {
        &self.symbols[(key.0 & !SYMBOL) as usize]
    }

    pub(crate) fn shared_symbol(&mut self, description: &JsStr) -> Key {
        let found = self.symbols.iter().position(|s| s.shared && s.description.as_ref() == Some(description));
        match found {
            Some(at) => Key(at as u32 | SYMBOL),
            None => {
                let key = self.symbol(Some(description.clone()), false);
                self.symbols.last_mut().unwrap().shared = true;
                key
            }
        }
    }

    pub fn is_private(&self, key: Key) -> bool {
        key.is_symbol() && self.symbol_info(key).private
    }

    /// The text of a key; for symbols what describes them.
    pub fn text(&self, key: Key) -> JsStr {
        if let Some(index) = key.as_index() {
            return index.to_string().into();
        }
        if key.is_symbol() {
            return self.symbol_info(key).description.clone().unwrap_or_else(|| "".into());
        }
        self.texts[key.0 as usize].clone()
    }

    pub(crate) fn len(&self) -> usize {
        self.texts.len() + self.symbols.len()
    }
}
