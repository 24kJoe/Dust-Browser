//! Pictures of pages, without a window.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use dust_net::{Request, Url, fetch};
use dust_render::{DirectWrite, Image, Surface};
use windows::Win32::Foundation::E_FAIL;
use windows::core::{Error, Result};

use crate::page::{Look, Page, Surroundings};

/// How long scripts may go on once everything is there, and altogether.
const REST: Duration = Duration::from_secs(1);
const MOST: Duration = Duration::from_secs(20);
const AT_ONCE: usize = 12;

/// Where the page for a picture comes from.
pub enum Source<'a> {
    Url(&'a Url),
    /// HTML, and the address that links in it are relative to.
    Html(&'a str, &'a Url),
}

/// Loads a page with everything on it, waits for it, and draws it. The size is in CSS pixels;
/// without a height, the picture is as tall as the page.
pub fn snapshot(source: Source, width: u32, height: Option<u32>, scale: f32) -> Result<Image> {
    snapshot_with_log(source, width, height, scale, &mut |_, _| {})
}

/// The same, and hands on what scripts have to say: how serious it is, and the text.
pub fn snapshot_with_log(source: Source, width: u32, height: Option<u32>, scale: f32, log: &mut dyn FnMut(&str, &str)) -> Result<Image> {
    let text = Rc::new(DirectWrite::new()?);
    let window = (width as f32, height.unwrap_or(800) as f32);
    let mut page = match source {
        Source::Html(html, url) => Page::with_scripts(html, url.clone(), text.clone(), window, scale),
        Source::Url(url) => {
            let response = fetch(&Request::new(url.clone())).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
            Page::from_response(&response, response.url.clone(), text.clone(), window, scale)
        }
    };
    // Nobody scrolls a picture.
    page.hide_bars();
    page.start_scripts(Surroundings { history: 1, ..Surroundings::default() });
    let start = Instant::now();
    let mut complete = None;
    let (sender, arrived) = channel();
    let (mut waiting, mut under_way) = (VecDeque::new(), 0);
    loop {
        page.run_timers();
        page.take_log().iter().for_each(|(level, text)| log(level, text));
        waiting.extend(page.take_wanted());
        while under_way < AT_ONCE {
            let Some(wanted) = waiting.pop_front() else { break };
            let (from, sender) = (page.url.clone(), sender.clone());
            under_way += 1;
            std::thread::spawn(move || {
                let response = fetch(&wanted.request(&from)).map_err(|e| e.to_string());
                let _ = sender.send(wanted.finish(response));
            });
        }
        let busy = under_way > 0;
        if !busy {
            if page.is_stale() {
                page.update();
                continue;
            }
            if complete.is_none() {
                page.finish_loading();
                page.follow(false);
                if page.is_whole() {
                    complete = Some(Instant::now());
                    continue;
                }
            }
        }
        // Scripts often put the page together only when all has arrived.
        let end = start + MOST;
        let end = if busy { end } else { end.min(complete.unwrap_or(start) + REST) };
        let next = page.wake_at().filter(|&at| at < end);
        if Instant::now() >= end || next.is_none() && !busy {
            break;
        }
        let pause = next.unwrap_or(end).saturating_duration_since(Instant::now());
        if let Ok(loaded) = arrived.recv_timeout(pause) {
            under_way -= 1;
            page.receive(loaded);
            // What has just come can lead to more.
            complete = complete.map(|_| Instant::now());
        }
    }
    if page.is_stale() {
        page.update();
    }
    let tall = height.is_none().then(|| page.size().1.min(16_000.0 / scale));
    let size = ((window.0 * scale) as u32, (tall.unwrap_or(window.1) * scale) as u32);
    let mut surface = Surface::in_memory(text, size, scale)?;
    let mut drawn = Ok(());
    page.show(&Look::default(), &mut |frame| drawn = surface.draw(frame));
    drawn?;
    surface.pixels()
}
