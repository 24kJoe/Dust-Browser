//! What makes the program one of the Mac's: the application object that Chromium needs, and the menu bar.

use super::{host, later, window};
use cef::application_mac::{CefAppProtocol, CrAppControlProtocol, CrAppProtocol};
use objc2::{ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, extern_methods, msg_send, rc::Retained, runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel}, sel};
use objc2_app_kit::{NSApp, NSApplication, NSApplicationDelegate, NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{NSString, NSUserDefaults, ns_string};
use std::cell::Cell;

#[derive(Default)]
struct Handling {
    event: Cell<bool>,
}

define_class!(
    /// Chromium has to know whether the application is just now handling an event.
    #[unsafe(super(NSApplication))]
    #[ivars = Handling]
    struct DustApplication;

    impl DustApplication {
        #[unsafe(method(sendEvent:))]
        unsafe fn send_event(&self, event: &NSEvent) {
            let before = self.is_handling();
            self.set_handling(true);
            let _: () = unsafe { msg_send![super(self), sendEvent: event] };
            self.set_handling(before);
        }

        /// The Mac's own way would end the process at once, in the middle of Chromium's work. Closing the window ends it in order.
        #[unsafe(method(terminate:))]
        unsafe fn terminate(&self, _sender: Option<&AnyObject>) {
            window::close();
        }
    }

    unsafe impl CrAppControlProtocol for DustApplication {
        #[unsafe(method(setHandlingSendEvent:))]
        unsafe fn _set_handling_send_event(&self, handling: Bool) {
            self.ivars().event.set(handling.as_bool());
        }
    }

    unsafe impl CrAppProtocol for DustApplication {
        #[unsafe(method(isHandlingSendEvent))]
        unsafe fn _is_handling_send_event(&self) -> Bool {
            Bool::new(self.ivars().event.get())
        }
    }

    unsafe impl CefAppProtocol for DustApplication {}
);

impl DustApplication {
    extern_methods! {
        #[unsafe(method(sharedApplication))]
        fn shared() -> Retained<Self>;

        #[unsafe(method(setHandlingSendEvent:))]
        fn set_handling(&self, handling: bool);

        #[unsafe(method(isHandlingSendEvent))]
        fn is_handling(&self) -> bool;
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        /// A click on Dust in the Dock.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        unsafe fn reopen(&self, _sender: &NSApplication, _visible: Bool) -> Bool {
            window::bring_forward();
            Bool::NO
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        unsafe fn restores_securely(&self, _sender: &NSApplication) -> Bool {
            Bool::YES
        }
    }

    impl Delegate {
        /// A line of the menu bar. Its tag says which one.
        #[unsafe(method(dustCommand:))]
        unsafe fn command(&self, sender: &NSMenuItem) {
            let Some((name, ..)) = usize::try_from(sender.tag()).ok().and_then(|at| COMMANDS.get(at)) else { return };
            later(move || if let Some(host) = host() { host.command(name) });
        }
    }
);

/// Name, words, key.
const COMMANDS: [(&str, &str, &str); 8] = [("new_tab", "New Tab", "t"), ("address", "Open Location\u{2026}", "l"), ("close_tab", "Close Tab", "w"), ("reload", "Reload", "r"), ("back", "Back", "["), ("forward", "Forward", "]"), ("next_tab", "Next Tab", "}"), ("previous_tab", "Previous Tab", "{")];

/// Makes the application object. This has to be the very first use of it.
pub fn install() {
    let _ = DustApplication::shared();
    let mtm = MainThreadMarker::new().expect("Dust starts on the main thread");
    assert!(NSApp(mtm).isKindOfClass(DustApplication::class()), "another application object was there first");
}

/// The rest, once the engine runs. What comes back has to be kept, because the application itself doesn't hold on to it.
pub fn finish() -> Retained<Delegate> {
    let mtm = MainThreadMarker::new().expect("Dust starts on the main thread");
    let delegate: Retained<Delegate> = unsafe { msg_send![super(Delegate::alloc(mtm).set_ivars(())), init] };
    let app = NSApp(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setMainMenu(Some(&menu_bar(mtm, &delegate)));
    delegate
}

fn line(mtm: MainThreadMarker, words: &str, action: Sel, key: &str) -> Retained<NSMenuItem> {
    // SAFETY: The selectors are the ones below, which take the sender like every action.
    unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(words), Some(action), &NSString::from_str(key)) }
}

fn menu_bar(mtm: MainThreadMarker, delegate: &Delegate) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let add = |title: &str, lines: Vec<Option<Retained<NSMenuItem>>>| {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        for line in lines {
            menu.addItem(&line.unwrap_or_else(|| NSMenuItem::separatorItem(mtm)));
        }
        let holder = NSMenuItem::new(mtm);
        holder.setSubmenu(Some(&menu));
        bar.addItem(&holder);
    };
    let own = |name: &str| {
        let at = COMMANDS.iter().position(|(n, ..)| *n == name)?;
        let item = line(mtm, COMMANDS[at].1, sel!(dustCommand:), COMMANDS[at].2);
        item.setTag(at as isize);
        // SAFETY: The delegate has this method, and lives as long as the program.
        unsafe { item.setTarget(Some(delegate)) };
        Some(Some(item))
    };
    let owns = |names: &[&str]| names.iter().filter_map(|name| own(name)).collect::<Vec<_>>();
    let others = line(mtm, "Hide Others", sel!(hideOtherApplications:), "h");
    others.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    add("Dust", vec![Some(line(mtm, "Hide Dust", sel!(hide:), "h")), Some(others), Some(line(mtm, "Show All", sel!(unhideAllApplications:), "")), None, Some(line(mtm, "Quit Dust", sel!(terminate:), "q"))]);
    add("File", owns(&["new_tab", "address", "close_tab"]));
    // Without these lines, the keys for copying and pasting do nothing on the Mac.
    let redo = line(mtm, "Redo", sel!(redo:), "z");
    redo.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
    add("Edit", vec![Some(line(mtm, "Undo", sel!(undo:), "z")), Some(redo), None, Some(line(mtm, "Cut", sel!(cut:), "x")), Some(line(mtm, "Copy", sel!(copy:), "c")), Some(line(mtm, "Paste", sel!(paste:), "v")), Some(line(mtm, "Select All", sel!(selectAll:), "a"))]);
    add("View", owns(&["reload", "back", "forward"]));
    let mut window = vec![Some(line(mtm, "Minimize", sel!(performMiniaturize:), "m")), Some(line(mtm, "Zoom", sel!(performZoom:), "")), None];
    window.extend(owns(&["next_tab", "previous_tab"]));
    add("Window", window);
    bar
}

/// Whether the Mac has its dark look.
pub fn is_dark() -> bool {
    NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleInterfaceStyle")).is_some_and(|style| style.to_string() == "Dark")
}
