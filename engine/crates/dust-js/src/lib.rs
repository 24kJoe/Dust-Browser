//! JavaScript for Dust, made from scratch: a scanner and parser, a compiler to small steps, and
//! a machine that runs them.
//!
//! This crate only knows the language. What a page offers its scripts is added by whoever
//! creates the [`Vm`], with functions written in Rust and [`Host`] objects.
//!
//! ```
//! use dust_js::{Env, Value, Vm};
//!
//! let mut vm = Vm::new(Env::default(), Box::new(()));
//! let result = vm.run_script("[1, 2, 3].map(x => x * 2).join()", "example.js", 1);
//! assert!(matches!(result, Ok(Value::Str(s)) if s.to_string() == "2,4,6"));
//! ```

mod ast;
mod big;
mod binary;
mod builtins;
mod code;
mod convert;
mod generate;
mod heap;
mod module;
mod names;
mod number;
mod parse;
mod promise;
mod proxy;
mod regex;
mod scan;
mod string;
mod vm;

pub use builtins::{class, getter, method, methods, species};
pub use heap::{ALL, CHANGEABLE, Exotic, HIDDEN, Heap, Host, Iter, Kind, LISTED, Native, NativeFn, Obj, Object, Slot, Special, Value, WRITABLE};
pub use names::{Key, Names, n};
pub use string::JsStr;
pub use vm::{Args, Env, Limits, Protos, Res, Vm, Wanted};
