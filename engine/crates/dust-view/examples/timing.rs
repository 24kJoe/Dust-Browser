//! Shows a page in a window and says how long everything took:
//!
//! `cargo run --release --example timing -- [--profile folder] address...`

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use dust_view::{Bounds, DustView, Event, address, open_profile};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

#[global_allocator]
static MEMORY: dust_view::Memory = dust_view::Memory;

const PATIENCE: Duration = Duration::from_secs(20);

fn main() {
    let mut pages: Vec<String> = std::env::args().skip(1).collect();
    if pages.first().is_some_and(|a| a == "--profile") && pages.len() > 1 {
        open_profile(std::path::Path::new(&pages[1])).expect("the folder can be used");
        pages.drain(..2);
    }
    unsafe {
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("Timing"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 40, 40, 1200, 900, None, None, None, None).expect("a window");
        let view = DustView::new(window, Bounds { x: 0, y: 0, width: 1180, height: 850 }).expect("a view");
        let (start, done) = (Rc::new(Cell::new(Instant::now())), Rc::new(Cell::new(false)));
        let (since, over) = (start.clone(), done.clone());
        view.on_event(move |_, event| {
            let what = match event {
                Event::AddressChanged(_) => "answered",
                Event::Shown => "shown",
                Event::Finished => "finished",
                Event::Failed { reason, .. } => return println!("  {reason}"),
                _ => return,
            };
            println!("  {what:9} {:6} ms", since.get().elapsed().as_millis());
            over.set(over.get() || what == "finished");
        });
        for page in pages {
            println!("{page}");
            start.set(Instant::now());
            done.set(false);
            if let Some(url) = address(&page) {
                view.navigate(&url.to_string());
            }
            let mut longest = Duration::ZERO;
            while !done.get() && start.get().elapsed() < PATIENCE {
                let mut message = MSG::default();
                let began = Instant::now();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    let one = Instant::now();
                    DispatchMessageW(&message);
                    longest = longest.max(one.elapsed());
                    if done.get() || began.elapsed() > PATIENCE {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("  longest pause {} ms", longest.as_millis());
        }
    }
}
