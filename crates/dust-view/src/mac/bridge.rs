//! The few lines of `chrome.webview` that Dust's own pages use to talk to the program.
//!
//! They exist only where three things hold: the program marked the view when it made it, the page is not inside another one,
//! and its address is that of Dust's own pages. The program asks the last two again for each message, see `own.rs`.

use super::text;
use cef::*;
use std::{cell::RefCell, collections::HashMap};

/// The mark of a view for Dust's own pages. Its value is their address.
pub const MARK: &str = "dust_own_pages";
/// The name of a message, both ways.
pub const MESSAGE: &str = "dust";

/// Gives the page its half, and gives back the function that hands it a message.
const MAKE: &str = r#"(send => {
  const heard = new Set(), parse = JSON.parse, write = JSON.stringify;
  const webview = Object.freeze({
    postMessage: message => { send(write(message)); },
    addEventListener: (type, listener) => { if (type === "message") heard.add(listener); },
    removeEventListener: (type, listener) => { if (type === "message") heard.delete(listener); },
  });
  Object.defineProperty(globalThis.chrome ??= {}, "webview", { value: webview });
  return text => { const event = { data: parse(text) }; for (const listener of [...heard]) listener(event); };
})"#;

thread_local! {
    /// The address that each marked view has to be at.
    static MARKED: RefCell<HashMap<i32, String>> = RefCell::new(HashMap::new());
    static LISTENERS: RefCell<HashMap<i32, (V8Context, V8Value)>> = RefCell::new(HashMap::new());
}

pub fn message(text: &str) -> Option<ProcessMessage> {
    let message = process_message_create(Some(&MESSAGE.into()))?;
    message.argument_list()?.set_string(0, Some(&text.into()));
    Some(message)
}

/// What a message says, if it is one of ours.
pub fn read(message: &ProcessMessage) -> Option<String> {
    if text(&message.name()) != MESSAGE {
        return None;
    }
    Some(text(&message.argument_list()?.string(0)))
}

/// Whether this is a page of Dust's own, and not one inside another.
pub fn is_own(frame: &Frame, origin: &str) -> bool {
    frame.is_main() == 1 && text(&frame.url()).starts_with(origin)
}

wrap_app! {
    pub struct Helper;

    impl App {
        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(Pages::new())
        }
    }
}

wrap_render_process_handler! {
    struct Pages;

    impl RenderProcessHandler {
        fn on_browser_created(&self, browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            let (Some(browser), Some(extra)) = (browser, extra_info) else { return };
            let origin = text(&extra.string(Some(&MARK.into())));
            if !origin.is_empty() {
                MARKED.with(|m| m.borrow_mut().insert(browser.identifier(), origin));
            }
        }

        fn on_browser_destroyed(&self, browser: Option<&mut Browser>) {
            if let Some(browser) = browser {
                let id = browser.identifier();
                MARKED.with(|m| m.borrow_mut().remove(&id));
                let _gone = LISTENERS.with(|l| l.borrow_mut().remove(&id));
            }
        }

        fn on_context_created(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(browser), Some(frame), Some(context)) = (browser, frame, context) else { return };
            let id = browser.identifier();
            let Some(origin) = MARKED.with(|m| m.borrow().get(&id).cloned()) else { return };
            if !is_own(frame, &origin) {
                return;
            }
            let (mut made, mut problem) = (None, None);
            if context.eval(Some(&MAKE.into()), None, 0, Some(&mut made), Some(&mut problem)) != 1 {
                return;
            }
            let send = v8_value_create_function(Some(&"send".into()), Some(&mut Send::new(frame.clone())));
            if let Some(listener) = made.and_then(|make| make.execute_function(None, Some(&[send]))) {
                let _before = LISTENERS.with(|l| l.borrow_mut().insert(id, (context.clone(), listener)));
            }
        }

        fn on_context_released(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(browser), Some(context)) = (browser, context) else { return };
            let id = browser.identifier();
            let ours = LISTENERS.with(|l| l.borrow().get(&id).map(|(c, _)| c.clone())).is_some_and(|c| c.is_same(Some(context)) == 1);
            if ours {
                let _gone = LISTENERS.with(|l| l.borrow_mut().remove(&id));
            }
        }

        fn on_process_message_received(&self, browser: Option<&mut Browser>, _frame: Option<&mut Frame>, source_process: ProcessId, message: Option<&mut ProcessMessage>) -> i32 {
            let (Some(browser), Some(message)) = (browser, message) else { return 0 };
            if source_process != ProcessId::BROWSER {
                return 0;
            }
            let Some(said) = read(message) else { return 0 };
            let listener = LISTENERS.with(|l| l.borrow().get(&browser.identifier()).cloned());
            if let Some((mut context, listener)) = listener
                && context.enter() == 1
            {
                let said = v8_value_create_string(Some(&said.as_str().into()));
                listener.execute_function_with_context(Some(&mut context), None, Some(&[said]));
                context.exit();
            }
            1
        }
    }
}

wrap_v8_handler! {
    struct Send {
        frame: Frame,
    }

    impl V8Handler {
        fn execute(&self, _name: Option<&CefString>, _object: Option<&mut V8Value>, arguments: Option<&[Option<V8Value>]>, _retval: Option<&mut Option<V8Value>>, _exception: Option<&mut CefString>) -> i32 {
            let said = arguments.and_then(|a| a.first()?.as_ref()).filter(|v| v.is_string() == 1).map(|v| text(&v.string_value()));
            if let Some(mut message) = said.and_then(|said| message(&said)) {
                self.frame.send_process_message(ProcessId::BROWSER, Some(&mut message));
            }
            1
        }
    }
}
