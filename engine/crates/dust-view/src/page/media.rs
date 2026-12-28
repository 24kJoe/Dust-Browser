//! Video and sound on a page. Players work by themselves; here they get what they want to load,
//! and their pictures and news are taken to the page. What `<video>` means to scripts is in
//! `dom.js`.

use std::fmt::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};

use dust_html::NodeId;
use dust_js::{NativeFn, Value, Vm};
use dust_media::{Happened, Player};
use dust_net::{Request, Response, Url, may_load};
use dust_render::Image;
use dust_svg::Scene;

use super::script::page;
use super::{Page, Stale, Wanted};

/// So often scripts hear where it is.
const TOLD: Duration = Duration::from_millis(250);
/// How high the controls are.
const BAR: f32 = 40.0;
/// No page plays more at once.
const MOST: usize = 24;

pub(super) struct Media {
    player: Player,
    /// Where the file is; pieces have none.
    url: Option<Url>,
    /// The other site has been asked whether scripts may see it.
    open: bool,
    foreign: bool,
    /// Answers for the player before this one are of no use.
    serial: u64,
    pub(super) picture: Option<Rc<Image>>,
    pub(super) size: Option<(f32, f32)>,
    duration: f64,
    playing: bool,
    silent: bool,
    next: Option<Instant>,
    told: Instant,
    /// Someone wants to hear of every picture.
    frames: bool,
    attached: bool,
}

/// A part of a file for a player.
#[derive(Clone, Debug)]
pub struct Part {
    node: NodeId,
    serial: u64,
    from: u64,
    to: u64,
    pub(super) request: Request,
}

pub struct PartLoaded {
    part: Part,
    result: Option<Response>,
}

impl Part {
    pub(super) fn finish(self, response: Result<Response, String>) -> PartLoaded {
        PartLoaded { part: self, result: response.ok().filter(|r| matches!(r.status, 200 | 206)) }
    }
}

impl Page {
    /// When a player has to be looked after.
    pub(super) fn media_wake(&self) -> Option<Instant> {
        self.media.values().filter_map(|m| m.next).min().into_iter().chain((!self.media_found.is_empty() && self.vm.is_some()).then(Instant::now)).min()
    }

    pub(super) fn media_part(&mut self, loaded: PartLoaded) {
        let PartLoaded { part, result } = loaded;
        let own = result.as_ref().is_some_and(|r| self.is_own(&r.url));
        let Some(media) = self.media.get_mut(&part.node).filter(|m| m.serial == part.serial) else { return };
        media.next = Some(Instant::now());
        let Some(response) = result else { return media.player.loaded(part.from, part.to, None, None) };
        media.foreign |= !media.open && !own && response.url.scheme != "data";
        let size = response.headers.iter().find(|(n, _)| n == "content-range").and_then(|(_, v)| v.rsplit('/').next()?.trim().parse().ok());
        if response.status == 206 {
            media.player.loaded(part.from, part.to, Some(response.body), size);
        } else {
            // The server does not know of parts and has sent everything.
            let size = response.body.len() as u64;
            media.player.loaded(0, part.to, Some(response.body), Some(size));
        }
    }

    /// Takes over what players have done since the last time.
    pub(super) fn look_after_media(&mut self) {
        if self.vm.is_some() {
            for node in std::mem::take(&mut self.media_found) {
                self.hook("media", &[Value::Num(node.0 as f64), "found".into()]);
            }
        }
        if self.media.is_empty() {
            return;
        }
        let now = Instant::now();
        let mut due: Vec<NodeId> = self.media.iter().filter(|(_, m)| m.next.is_some_and(|n| n <= now)).map(|(n, _)| *n).collect();
        due.sort_unstable_by_key(|n| n.0);
        for node in due {
            let attached = self.doc.is_attached(node);
            let Some(media) = self.media.get_mut(&node) else { continue };
            let news = media.player.poll();
            media.next = news.again.map(|a| now + a);
            let mut tell: Vec<(&str, Vec<Value>)> = Vec::new();
            if let Some(p) = news.picture {
                media.size = Some((p.width as f32, p.height as f32));
                media.picture = Some(Rc::new(Image { width: p.width, height: p.height, pixels: p.pixels }));
                self.new_pictures |= attached;
                if media.frames {
                    media.frames = false;
                    tell.push(("frame", vec![media.player.place().into(), (p.width as f64).into(), (p.height as f64).into()]));
                }
            }
            for h in news.happened {
                tell.push(match h {
                    Happened::Known(info) => {
                        media.duration = info.duration.map_or(f64::INFINITY, |d| d as f64 / 1e7);
                        let size = (info.width as f32, info.height as f32);
                        if info.video && media.size.is_none_or(|s| s != size) {
                            media.size = Some(size);
                            self.stale = self.stale.max(Stale::Layout);
                        }
                        media.silent = !info.sound;
                        ("known", vec![media.duration.into(), (size.0 as f64).into(), (size.1 as f64).into(), info.sound.into()])
                    }
                    Happened::Ready(n) => ("ready", vec![(n as f64).into()]),
                    Happened::Sought => ("sought", vec![]),
                    Happened::Ended => {
                        media.playing = false;
                        ("ended", vec![])
                    }
                    Happened::Progress => ("progress", vec![]),
                    Happened::Added(n, well) => ("added", vec![(n as f64).into(), well.into()]),
                    Happened::Removed(n) => ("added", vec![(n as f64).into(), true.into()]),
                    Happened::Failed(why) => ("failed", vec![why.into()]),
                });
            }
            if media.playing && now.duration_since(media.told) >= TOLD {
                media.told = now;
                tell.push(("time", vec![]));
            }
            // What has been taken off the page falls silent.
            if std::mem::replace(&mut media.attached, attached) && !attached {
                tell.push(("gone", vec![]));
            }
            let (serial, url, open) = (media.serial, media.url.clone(), media.open);
            for (from, to) in news.wants {
                let Some(url) = &url else { break };
                let headers = vec![("Range".to_string(), format!("bytes={from}-{to}"))];
                let request = Request { headers, from: Some(self.url.clone()), script: open, ..Request::new(url.clone()) };
                self.wanted.push(Wanted::Media(Box::new(Part { node, serial, from, to, request })));
            }
            if !tell.is_empty() && self.doc.attr(node, "controls").is_some() {
                self.stale = self.stale.max(Stale::Drawing);
            }
            for (what, more) in tell {
                let mut args = vec![Value::Num(node.0 as f64), what.into()];
                args.extend(more);
                self.hook("media", &args);
            }
        }
    }

    /// What is drawn over a video or a sound, if it is to have controls.
    pub(super) fn controls_of(&self, node: NodeId, (width, height): (f32, f32)) -> Option<String> {
        if !matches!(self.doc.name(node), "video" | "audio") || self.doc.attr(node, "controls").is_none() || width < 60.0 || height < BAR {
            return None;
        }
        let media = self.media.get(&node);
        let playing = media.is_some_and(|m| m.playing);
        if playing && self.doc.name(node) == "video" && !self.hovered.contains(&node) {
            return None;
        }
        let place = media.map_or(0.0, |m| m.player.place());
        let duration = media.map_or(f64::NAN, |m| m.duration);
        let muted = self.media_muted.contains(&node);
        Some(format!("{}{}:{width}:{height}:{}:{}:{}:{}", CONTROLS, node.0, playing as u8, muted as u8, place as u64, if duration.is_finite() { duration as i64 } else { -1 }))
    }
}

/// What the keys of controls begin with.
pub(super) const CONTROLS: &str = "controls:";

/// Draws controls by their key.
pub(super) fn draw_controls(key: &str) -> Option<Scene> {
    let parts: Vec<f64> = key.strip_prefix(CONTROLS)?.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [_, width, height, playing, muted, place, duration] = parts[..] else { return None };
    let clock = |s: f64| if s >= 3600.0 { format!("{}:{:02}:{:02}", s as u64 / 3600, s as u64 / 60 % 60, s as u64 % 60) } else { format!("{}:{:02}", s as u64 / 60, s as u64 % 60) };
    let top = height - BAR as f64;
    let middle = top + 20.0;
    let mut svg = format!("<svg width='{width}' height='{height}' viewBox='0 0 {width} {height}'><rect y='{top}' width='{width}' height='{BAR}' fill='#111' fill-opacity='.72'/><g fill='#fff'>");
    let _ = if playing > 0.0 { write!(svg, "<path d='M14 {}h4v14h-4zM22 {}h4v14h-4z'/>", middle - 7.0, middle - 7.0) } else { write!(svg, "<path d='M14 {}v16l13-8z'/>", middle - 8.0) };
    let time = if duration >= 0.0 { format!("{} / {}", clock(place), clock(duration)) } else { clock(place) };
    let _ = write!(svg, "<text x='38' y='{}' font-family='Segoe UI' font-size='12'>{time}</text>", middle + 4.0);
    let (from, to) = timeline(width);
    if to > from {
        let at = if duration > 0.0 { from + (to - from) * (place / duration).clamp(0.0, 1.0) } else { from };
        let _ = write!(svg, "<rect x='{from}' y='{}' width='{}' height='4' rx='2' fill-opacity='.35'/><rect x='{from}' y='{}' width='{}' height='4' rx='2'/><circle cx='{at}' cy='{middle}' r='6'/>", middle - 2.0, to - from, middle - 2.0, at - from);
    }
    let x = width - 30.0;
    let _ = write!(svg, "<path d='M{x} {}h4l5-5v14l-5-5h-4z'/>", middle - 2.0);
    let _ = if muted > 0.0 {
        write!(svg, "<path d='M{} {}l6 6m0-6l-6 6' stroke='#fff' stroke-width='1.5'/>", x + 12.0, middle - 3.0)
    } else {
        write!(svg, "<path d='M{} {}a5 5 0 0 1 0 8' fill='none' stroke='#fff' stroke-width='1.5'/>", x + 12.0, middle - 4.0)
    };
    svg.push_str("</g></svg>");
    Scene::parse(&svg)
}

/// Where the time line begins and ends; `dom.js` knows it, too.
fn timeline(width: f64) -> (f64, f64) {
    (130.0, width - 44.0)
}

fn seen(vm: &mut Vm, v: Option<&Value>) -> Option<NodeId> {
    match v {
        Some(Value::Num(n)) if *n >= 0.0 && (*n as usize) < page(vm).doc.len() => Some(NodeId(*n as usize)),
        _ => None,
    }
}

fn number(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Num(n)) => *n,
        Some(Value::Bool(b)) => *b as u8 as f64,
        _ => 0.0,
    }
}

const NOTHING: Value = Value::Undefined;

/// Does something with the player of the first argument, and looks after it soon.
macro_rules! player {
    ($vm:ident, $a:ident, $v:ident, $m:ident, $do:expr) => {{
        let $v = $a.all($vm);
        if let Some(n) = seen($vm, $v.first())
            && let Some($m) = page($vm).media.get_mut(&n)
        {
            $m.next = Some(Instant::now());
            $do;
        }
        Ok(NOTHING)
    }};
}

pub(super) const MEDIA: &[(&str, usize, NativeFn)] = &[
    ("mediaCanPlay", 2, |vm, a| {
        let (kind, pieces) = (a.get(vm, 0), a.get(vm, 1));
        let kind = vm.to_text(&kind)?;
        Ok(dust_media::can_play(&kind, vm.truthy(&pieces)).into())
    }),
    // The element, its address or nothing for pieces, and whether the other site is to be asked.
    ("mediaOpen", 3, |vm, a| {
        let v = a.all(vm);
        let Some(node) = seen(vm, v.first()) else { return Ok(false.into()) };
        let url = match v.get(1) {
            Some(u @ Value::Str(_)) => {
                let text = vm.to_text(u)?;
                let from = page(vm).url.clone();
                let Some(url) = Url::parse(&text).filter(|u| may_load(&from, u)) else { return Ok(false.into()) };
                Some(url)
            }
            _ => None,
        };
        let page = page(vm);
        if page.media.len() >= MOST && !page.media.contains_key(&node) {
            // Those that nobody can see or hear make room.
            let idle = page.media.iter().find(|(n, m)| !m.playing && !page.doc.is_attached(**n)).map(|(n, _)| *n);
            match idle {
                Some(n) => _ = page.media.remove(&n),
                None => return Ok(false.into()),
            }
        }
        page.media_serial += 1;
        let open = number(v.get(2)) > 0.0 && url.as_ref().is_some_and(|u| !page.is_own(u) && u.scheme != "data");
        let media = Media {
            player: if url.is_some() { Player::file() } else { Player::pieces() },
            foreign: !open && url.as_ref().is_some_and(|u| !page.is_own(u) && u.scheme != "data"),
            url, open, serial: page.media_serial, picture: None, size: None, duration: f64::NAN, playing: false, silent: false,
            next: Some(Instant::now()), told: Instant::now(), frames: false, attached: page.doc.is_attached(node),
        };
        page.media.insert(node, media);
        Ok(true.into())
    }),
    ("mediaClose", 1, |vm, a| {
        let v = a.all(vm);
        if let Some(n) = seen(vm, v.first()) && page(vm).media.remove(&n).is_some() {
            page(vm).stale = Stale::Layout;
        }
        Ok(NOTHING)
    }),
    ("mediaPlay", 2, |vm, a| {
        // The controls look different now.
        page(vm).stale = page(vm).stale.max(Stale::Drawing);
        player!(vm, a, v, m, { m.playing = number(v.get(1)) > 0.0; m.player.play(m.playing) })
    }),
    ("mediaSeek", 2, |vm, a| player!(vm, a, v, m, m.player.seek(number(v.get(1))))),
    ("mediaSpeed", 3, |vm, a| player!(vm, a, v, m, m.player.set_speed(number(v.get(1)), number(v.get(2)) > 0.0))),
    ("mediaVolume", 3, |vm, a| {
        let v = a.all(vm);
        let muted = number(v.get(2)) > 0.0;
        if let Some(n) = seen(vm, v.first()) {
            let page = page(vm);
            if muted { page.media_muted.insert(n) } else { page.media_muted.remove(&n) };
            page.stale = page.stale.max(Stale::Drawing);
        }
        player!(vm, a, v, m, m.player.set_volume(if muted { 0.0 } else { number(v.get(1)) as f32 }))
    }),
    ("mediaFrames", 1, |vm, a| player!(vm, a, _v, m, m.frames = true)),
    ("mediaPlace", 1, |vm, a| {
        let v = a.all(vm);
        let place = seen(vm, v.first()).and_then(|n| page(vm).media.get(&n)).map_or(0.0, |m| m.player.place());
        Ok(place.into())
    }),
    ("mediaCounts", 1, |vm, a| {
        let v = a.all(vm);
        let counts = seen(vm, v.first()).and_then(|n| page(vm).media.get(&n)).map_or((0, 0), |m| m.player.counts());
        Ok(vm.array(vec![(counts.0 as f64).into(), (counts.1 as f64).into()]).into())
    }),
    // Of one source, or of all of it if there is no number.
    ("mediaBuffered", 2, |vm, a| {
        let v = a.all(vm);
        let source = if let Some(Value::Num(n)) = v.get(1) { Some(*n as usize) } else { None };
        let all = seen(vm, v.first()).and_then(|n| page(vm).media.get(&n)).map_or(Vec::new(), |m| m.player.buffered(source));
        let all = all.into_iter().flat_map(|(a, b)| [Value::Num(a), Value::Num(b)]).collect();
        Ok(vm.array(all).into())
    }),
    ("mediaSource", 1, |vm, a| {
        let v = a.all(vm);
        let number = seen(vm, v.first()).and_then(|n| page(vm).media.get_mut(&n)).map(|m| m.player.add_source());
        Ok(number.map_or(-1.0, |n| n as f64).into())
    }),
    ("mediaDropSource", 2, |vm, a| player!(vm, a, v, m, m.player.remove_source(number(v.get(1)) as usize))),
    ("mediaResetSource", 2, |vm, a| player!(vm, a, v, m, m.player.reset_source(number(v.get(1)) as usize))),
    ("mediaWindow", 5, |vm, a| player!(vm, a, v, m, m.player.set_window(number(v.get(1)) as usize, number(v.get(2)), number(v.get(3)), number(v.get(4))))),
    ("mediaAppend", 3, |vm, a| {
        let data = a.get(vm, 2);
        let Some(bytes) = vm.bytes_of(&data).map(<[u8]>::to_vec) else { return Err(vm.type_error("The value is not of type 'BufferSource'.")) };
        player!(vm, a, v, m, m.player.append(number(v.get(1)) as usize, bytes))
    }),
    ("mediaRemove", 4, |vm, a| player!(vm, a, v, m, m.player.remove(number(v.get(1)) as usize, number(v.get(2)), number(v.get(3))))),
    ("mediaEnd", 2, |vm, a| player!(vm, a, v, m, m.player.end(number(v.get(1)) > 0.0))),
    ("mediaDuration", 2, |vm, a| player!(vm, a, v, m, { m.duration = number(v.get(1)); m.player.set_duration(m.duration) })),
];

impl Media {
    /// Whether scripts may not look at its pictures.
    pub(super) fn is_foreign(&self) -> bool {
        self.foreign
    }
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
