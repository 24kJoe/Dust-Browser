//! The window with its layers, and the small window for menus.

use super::{Own, OwnPages, bridge, host, later, own::OwnClient, page::PageClient};
use crate::{PageId, Place};
use cef::*;
use objc2_app_kit::NSView;
use std::{cell::RefCell, collections::HashMap};

const FIRST_SIZE: Size = Size { width: 1200, height: 800 };
const LEAST_SIZE: Size = Size { width: 480, height: 320 };
/// As high as the row of tabs, which puts the Mac's three buttons in its middle.
const ROW_HEIGHT: f32 = 46.0;
/// No menu is larger. While it is hidden it has this size, so that its page can measure itself freely.
const MENU_ROOM: Size = Size { width: 900, height: 1000 };

struct Stage {
    window: Option<Window>,
    ui: Option<BrowserView>,
    menu: Option<(Window, BrowserView)>,
    pages: HashMap<PageId, (BrowserView, OverlayController)>,
    front: Option<PageId>,
    place: Place,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
}

/// A look at the stage. What is needed from it has to be taken out first, because the engine may come back here while it works.
fn stage<T>(look: impl FnOnce(&mut Stage) -> Option<T>) -> Option<T> {
    STAGE.with(|s| s.borrow_mut().as_mut().and_then(look))
}

fn window() -> Option<Window> {
    stage(|s| s.window.clone())
}

fn page(id: PageId) -> Option<BrowserView> {
    stage(|s| s.pages.get(&id).map(|(view, _)| view.clone()))
}

fn browser(id: PageId) -> Option<Browser> {
    page(id)?.browser()
}

fn own_view(pages: OwnPages, own: Own, background: u32, context: &mut RequestContext) -> Option<BrowserView> {
    let mark = dictionary_value_create()?;
    mark.set_string(Some(&bridge::MARK.into()), Some(&pages.origin.into()));
    let address = match own {
        Own::Window => pages.origin.to_owned(),
        Own::Menu => format!("{}menu", pages.origin),
    };
    let settings = BrowserSettings { background_color: background, ..Default::default() };
    browser_view_create(Some(&mut OwnClient::new(own, pages.origin)), Some(&address.as_str().into()), Some(&settings), Some(&mut mark.clone()), Some(context), Some(&mut Alone::new()))
}

pub(super) fn open(pages: OwnPages, background: u32, mut context: RequestContext) {
    let ui = own_view(pages, Own::Window, background, &mut context);
    let menu = own_view(pages, Own::Menu, background, &mut context);
    let (Some(ui), Some(menu)) = (ui, menu) else { return quit_message_loop() };
    STAGE.with(|s| *s.borrow_mut() = Some(Stage { window: None, ui: Some(ui), menu: None, pages: HashMap::new(), front: None, place: Place { x: 0, y: 0, width: 1, height: 1 } }));
    if window_create_top_level(Some(&mut Main::new())).is_none() {
        return quit_message_loop();
    }
    if let Some(window) = window_create_top_level(Some(&mut Menu::new(menu.clone()))) {
        stage(|s| { s.menu = Some((window, menu)); Some(()) });
    }
}

/// Lets go of everything of the engine, before the engine goes.
pub(super) fn forget() {
    let _last = STAGE.with(|s| s.borrow_mut().take());
}

pub(super) fn bring_forward() {
    if let Some(window) = window() {
        window.restore();
        window.activate();
    }
}

pub(super) fn drag_by(regions: Option<&[DraggableRegion]>) {
    if let Some(window) = window() {
        window.set_draggable_regions(regions);
    }
}

// Pages without anything of Chrome's own around them. Only of these, several fit into one window.
wrap_browser_view_delegate! {
    struct Alone {}

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_window_delegate! {
    struct Main {}

    impl ViewDelegate {
        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            LEAST_SIZE
        }

        fn on_layout_changed(&self, _view: Option<&mut View>, _new_bounds: Option<&Rect>) {
            if let Some(host) = host() {
                host.laid_out();
            }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            let Some(window) = window else { return };
            let Some(ui) = stage(|s| { s.window = Some(window.clone()); s.ui.clone() }) else { return };
            window.set_title(Some(&"Dust".into()));
            window.add_child_view(Some(&mut View::from(&ui)));
            window.center_window(Some(&FIRST_SIZE));
            window.show();
            ui.request_focus();
        }

        fn on_window_closing(&self, _window: Option<&mut Window>) {
            // Everything that lies over the window goes before it. Dropping the last hold on a page ends it.
            let pages: Vec<_> = stage(|s| Some(s.pages.drain().map(|(_, page)| page).collect())).unwrap_or_default();
            for (view, over) in pages {
                over.destroy();
                drop(view);
            }
            if let Some((menu, _)) = stage(|s| s.menu.take()) {
                menu.close();
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            let _gone = stage(|s| Some((s.window.take(), s.ui.take())));
        }

        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            stage(|s| s.ui.clone()).and_then(|ui| ui.browser()).and_then(|b| b.host()).map_or(1, |h| h.try_close_browser())
        }

        fn can_resize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn can_maximize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn can_minimize(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn on_window_fullscreen_transition(&self, window: Option<&mut Window>, is_completed: i32) {
            // The window left the whole screen, perhaps by its own button. No page may go on as if it had it.
            if is_completed == 1 && window.is_some_and(|w| w.is_fullscreen() == 0) {
                let pages: Vec<_> = stage(|s| Some(s.pages.values().map(|(view, _)| view.clone()).collect())).unwrap_or_default();
                for host in pages.iter().filter_map(|view| view.browser()?.host()).filter(|host| host.is_fullscreen() == 1) {
                    host.exit_fullscreen(0);
                }
            }
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn with_standard_window_buttons(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn titlebar_height(&self, _window: Option<&mut Window>, titlebar_height: Option<&mut f32>) -> i32 {
            if let Some(height) = titlebar_height {
                *height = ROW_HEIGHT;
            }
            1
        }

        fn on_theme_colors_changed(&self, _window: Option<&mut Window>, _chrome_theme: i32) {
            if let Some(host) = host() {
                host.look_changed();
            }
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

wrap_window_delegate! {
    struct Menu {
        view: BrowserView,
    }

    impl ViewDelegate {}

    impl PanelDelegate {}

    impl WindowDelegate {
        fn on_window_created(&self, window: Option<&mut Window>) {
            if let Some(window) = window {
                window.add_child_view(Some(&mut View::from(&self.view)));
            }
        }

        fn on_window_activation_changed(&self, window: Option<&mut Window>, active: i32) {
            if let (Some(window), Some(host)) = (window, host())
                && active == 0
                && window.is_visible() == 1
            {
                host.menu_left();
            }
        }

        fn parent_window(&self, _window: Option<&mut Window>, _is_menu: Option<&mut i32>, _can_activate_menu: Option<&mut i32>) -> Option<Window> {
            self::window()
        }

        fn initial_bounds(&self, _window: Option<&mut Window>) -> Rect {
            Rect { x: 0, y: 0, width: MENU_ROOM.width, height: MENU_ROOM.height }
        }

        fn initial_show_state(&self, _window: Option<&mut Window>) -> ShowState {
            ShowState::HIDDEN
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        // What isn't said here is no: this window can't be made larger, smaller or put away.
        fn can_close(&self, _window: Option<&mut Window>) -> i32 {
            1
        }

        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }
    }
}

// What the program can do with all this.

/// Tells one of Dust's own pages something, which has to be JSON.
pub fn send(to: Own, json: &str) {
    let view = stage(|s| match to {
        Own::Window => s.ui.clone(),
        Own::Menu => s.menu.as_ref().map(|(_, view)| view.clone()),
    });
    if let Some(frame) = view.and_then(|v| v.browser()).and_then(|b| b.main_frame())
        && let Some(mut message) = bridge::message(json)
    {
        frame.send_process_message(ProcessId::RENDERER, Some(&mut message));
    }
}

/// The size of the window inside, in points.
pub fn size() -> (i32, i32) {
    window().map_or((0, 0), |w| { let bounds = w.client_area_bounds_in_screen(); (bounds.width, bounds.height) })
}

/// How many pixels a point has on the window's screen.
pub fn scale() -> f64 {
    window().and_then(|w| w.display()).map_or(1.0, |d| f64::from(d.device_scale_factor()))
}

pub fn set_title(title: &str) {
    if let Some(window) = window() {
        window.set_title(Some(&title.into()));
    }
}

pub fn set_fullscreen(on: bool) {
    if let Some(window) = window() {
        window.set_fullscreen(i32::from(on));
    }
}

/// Asks the window to close. The program ends after it.
pub fn close() {
    if let Some(window) = window() {
        window.close();
    }
}

/// Makes a page that nobody sees yet.
pub fn create_page(id: PageId, url: &str) {
    let Some(window) = window() else { return };
    let Some(view) = browser_view_create(Some(&mut PageClient::new(id)), Some(&url.into()), Some(&BrowserSettings::default()), None, None, Some(&mut Alone::new())) else { return };
    let Some(over) = window.add_overlay_view(Some(&mut View::from(&view)), DockingMode::CUSTOM, 1) else { return };
    stage(|s| s.pages.insert(id, (view, over)));
}

pub fn remove_page(id: PageId) {
    let Some((view, over)) = stage(|s| { s.front.take_if(|front| *front == id); s.pages.remove(&id) }) else { return };
    // The order counts: the engine gives the view back first, and ends its page with the last hold on it.
    over.destroy();
    drop(view);
}

/// Puts this page over the interface, and hides the others.
pub fn show_page(id: Option<PageId>) {
    let Some((place, all)) = stage(|s| {
        s.front = id;
        Some((s.place, s.pages.iter().map(|(id, (_, over))| (*id, over.clone())).collect::<Vec<_>>()))
    }) else { return };
    for (_, over) in all.iter().filter(|(page, _)| Some(*page) != id) {
        over.set_visible(0);
    }
    for (_, over) in all.iter().filter(|(page, _)| Some(*page) == id) {
        over.set_bounds(Some(&rect(place)));
        over.set_visible(1);
    }
}

pub fn place_pages(place: Place) {
    let over = stage(|s| {
        s.place = place;
        s.pages.get(&s.front?).map(|(_, over)| over.clone())
    });
    if let Some(over) = over {
        over.set_bounds(Some(&rect(place)));
    }
}

fn rect(place: Place) -> Rect {
    Rect { x: place.x, y: place.y, width: place.width.max(1), height: place.height.max(1) }
}

pub fn load(id: PageId, url: &str) {
    if let Some(frame) = browser(id).and_then(|b| b.main_frame()) {
        frame.load_url(Some(&url.into()));
    }
}

pub fn go_back(id: PageId) {
    if let Some(browser) = browser(id) {
        browser.go_back();
    }
}

pub fn go_forward(id: PageId) {
    if let Some(browser) = browser(id) {
        browser.go_forward();
    }
}

pub fn reload(id: PageId) {
    if let Some(browser) = browser(id) {
        browser.reload();
    }
}

pub fn stop(id: PageId) {
    if let Some(browser) = browser(id) {
        browser.stop_load();
    }
}

/// Gives the keyboard to a page, or to Dust's own.
pub fn focus(id: Option<PageId>) {
    let view = match id {
        Some(id) => page(id),
        None => stage(|s| s.ui.clone()),
    };
    if let Some(view) = view {
        view.request_focus();
        // The engine does that a moment later, and only inside of the window that the view is in. This has to follow it.
        later(move || take_keyboard(&view));
    }
}

/// Makes the window that this view is in the one that gets the keys. It doesn't bring Dust before other programs.
fn take_keyboard(view: &BrowserView) {
    let Some(host) = view.browser().and_then(|b| b.host()) else { return };
    // SAFETY: On the Mac this is the NSView that the browser is in, or nothing. This is the main thread, and nothing closes the window meanwhile.
    let Some(inside) = (unsafe { host.window_handle().cast::<NSView>().as_ref() }) else { return };
    if let Some(window) = inside.window().filter(|w| w.isVisible()) {
        window.makeKeyWindow();
    }
}

/// Shows the menu window. `right` and `top` are where its right upper corner goes, seen from the window. Everything is in points.
pub fn show_menu(right: i32, top: i32, width: i32, height: i32) {
    let (Some(window), Some((menu, view))) = (window(), stage(|s| s.menu.clone())) else { return };
    let inside = window.client_area_bounds_in_screen();
    let x = (inside.x + right - width).max(inside.x);
    menu.set_bounds(Some(&Rect { x, y: inside.y + top, width: width.clamp(1, MENU_ROOM.width), height: height.clamp(1, MENU_ROOM.height) }));
    menu.show();
    view.request_focus();
}

pub fn hide_menu() {
    let (Some(window), Some((menu, _))) = (window(), stage(|s| s.menu.clone())) else { return };
    // Someone who went to another program must not be brought back.
    let had_keyboard = menu.is_active() == 1;
    menu.hide();
    if had_keyboard {
        window.activate();
    }
    // Room to measure the next one. Setting a size must not bring it back, so this comes last.
    later(move || menu.set_size(Some(&MENU_ROOM)));
}
