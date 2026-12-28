//! Transitions and animations: what is on its way from one style to another.
//!
//! The cascade works out how things look at rest. [`Motion`] remembers that from one time to the
//! next, and says how they look in between. Times are in milliseconds, on any clock that only
//! goes forward.

use std::rc::Rc;
use std::sync::Arc;

use dust_html::{Element, NodeId};

use crate::cascade::Styles;
use crate::fast::FastMap;
use crate::mix::{MIXED, can_mix, back_and_forth, differs, longhands, mix, one_of};
use crate::parser::{Declaration, Keyframes};
use crate::properties::{Context, apply, comes_first, has_variables, substitute};
use crate::selector::PseudoElement;
use crate::style::{ComputedStyle, Display};
use crate::token::{Token, components, function, split_commas, trim};

/// How far something is, for how much of its time is over.
#[derive(Clone, PartialEq, Debug)]
pub enum Timing {
    Cubic([f32; 4]),
    /// How many, and whether there is one at the very beginning and at the very end.
    Steps(u32, bool, bool),
    /// Straight lines between points.
    Lines(Rc<[(f32, f32)]>),
}

impl Timing {
    pub const LINEAR: Timing = Timing::Cubic([0.0, 0.0, 1.0, 1.0]);
    pub const EASE: Timing = Timing::Cubic([0.25, 0.1, 0.25, 1.0]);

    pub fn at(&self, t: f32) -> f32 {
        match self {
            Timing::Cubic([a, b, c, d]) if a == b && c == d => t,
            Timing::Cubic(_) if t <= 0.0 || t >= 1.0 => t.clamp(0.0, 1.0),
            Timing::Cubic([x1, y1, x2, y2]) => {
                let curve = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s) * (1.0 - s) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
                // Across it only ever goes forward.
                let (mut low, mut high) = (0.0f32, 1.0f32);
                for _ in 0..20 {
                    let middle = (low + high) / 2.0;
                    if curve(*x1, *x2, middle) < t { low = middle } else { high = middle }
                }
                curve(*y1, *y2, (low + high) / 2.0)
            }
            Timing::Steps(count, first, last) => {
                let gaps = (*count as i64 - 1 + *first as i64 + *last as i64).max(1) as f32;
                let step = (t * *count as f32 + 1e-4).floor().min(*count as f32 - if t < 1.0 { 1.0 } else { 0.0 });
                ((step + *first as i32 as f32) / gaps).clamp(0.0, 1.0)
            }
            Timing::Lines(points) => {
                let after = points.iter().position(|p| p.0 > t).unwrap_or(points.len()).clamp(1, points.len() - 1);
                let (a, b) = (points[after - 1], points[after]);
                if b.0 <= a.0 { b.1 } else { a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0) }
            }
        }
    }

    pub fn parse(part: &[Token]) -> Option<Self> {
        if let [Token::Ident(word)] = part {
            return Some(match word.to_ascii_lowercase().as_str() {
                "linear" => Self::LINEAR,
                "ease" => Self::EASE,
                "ease-in" => Self::Cubic([0.42, 0.0, 1.0, 1.0]),
                "ease-out" => Self::Cubic([0.0, 0.0, 0.58, 1.0]),
                "ease-in-out" => Self::Cubic([0.42, 0.0, 0.58, 1.0]),
                "step-start" => Self::Steps(1, true, false),
                "step-end" => Self::Steps(1, false, true),
                _ => return None,
            });
        }
        let (name, args) = function(part)?;
        let args = split_commas(args);
        match name.to_ascii_lowercase().as_str() {
            "cubic-bezier" => {
                let numbers: Option<Vec<f32>> = args.iter().map(|a| if let [Token::Number(n)] = trim(a) { Some(*n) } else { None }).collect();
                let n: [f32; 4] = numbers?.try_into().ok()?;
                ((0.0..=1.0).contains(&n[0]) && (0.0..=1.0).contains(&n[2])).then_some(Self::Cubic(n))
            }
            "steps" => {
                let [Token::Number(count)] = trim(args.first()?) else { return None };
                let (first, last) = match args.get(1).map(|a| trim(a)) {
                    None => (false, true),
                    Some([Token::Ident(word)]) => match word.to_ascii_lowercase().as_str() {
                        "start" | "jump-start" => (true, false),
                        "end" | "jump-end" => (false, true),
                        "jump-both" => (true, true),
                        "jump-none" => (false, false),
                        _ => return None,
                    },
                    Some(_) => return None,
                };
                (*count >= 1.0).then_some(Self::Steps(*count as u32, first, last))
            }
            "linear" => {
                let mut points: Vec<(Option<f32>, f32)> = Vec::new();
                for arg in args {
                    let mut value = None;
                    let mut places = Vec::new();
                    for part in components(arg) {
                        match part {
                            [Token::Number(n)] => value = Some(*n),
                            [Token::Percent(p)] => places.push(p / 100.0),
                            _ => return None,
                        }
                    }
                    let value = value?;
                    if places.is_empty() {
                        points.push((None, value));
                    }
                    points.extend(places.into_iter().map(|p| (Some(p), value)));
                }
                if points.len() < 2 {
                    return None;
                }
                let last = points.len() - 1;
                points[0].0 = points[0].0.or(Some(0.0));
                points[last].0 = points[last].0.or(Some(1.0));
                // Those without a place spread evenly between those that have one.
                let mut out: Vec<(f32, f32)> = Vec::new();
                let mut next = 0;
                for (i, (place, value)) in points.iter().enumerate() {
                    let before = out.last().map_or(0.0, |p| p.0);
                    if next < i {
                        next = i;
                    }
                    while points[next].0.is_none() {
                        next += 1;
                    }
                    let place = place.unwrap_or_else(|| before + (points[next].0.unwrap_or(1.0) - before) / (next - i + 1) as f32);
                    out.push((place.max(before), *value));
                }
                Some(Self::Lines(out.into()))
            }
            _ => None,
        }
    }
}

/// What `transition` or `animation` holds: lists that are each repeated as often as needed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Moves {
    /// Properties, or the names of `@keyframes`.
    pub names: Vec<String>,
    pub durations: Vec<f32>,
    pub delays: Vec<f32>,
    pub timings: Vec<Timing>,
    // Only for animations.
    pub counts: Vec<f32>,
    /// Whether it goes backwards, and whether it turns around each time.
    pub directions: Vec<(bool, bool)>,
    /// Whether it shows before it begins, and after it ends.
    pub fills: Vec<(bool, bool)>,
    pub paused: Vec<bool>,
}

impl Moves {
    fn spec(&self, i: usize) -> Spec {
        fn pick<T: Clone>(list: &[T], i: usize, or: T) -> T {
            if list.is_empty() { or } else { list[i % list.len()].clone() }
        }
        Spec {
            duration: pick(&self.durations, i, 0.0),
            delay: pick(&self.delays, i, 0.0),
            timing: pick(&self.timings, i, Timing::EASE),
            count: pick(&self.counts, i, 1.0),
            direction: pick(&self.directions, i, (false, false)),
            fill: pick(&self.fills, i, (false, false)),
        }
    }

    fn paused(&self, i: usize) -> bool {
        !self.paused.is_empty() && self.paused[i % self.paused.len()]
    }
}

fn time(part: &[Token]) -> Option<f32> {
    match part {
        [Token::Dimension(n, unit)] if unit == "s" => Some(n * 1000.0),
        [Token::Dimension(n, unit)] if unit == "ms" => Some(*n),
        [Token::Number(0.0)] => Some(0.0),
        _ => None,
    }
}

fn count(part: &[Token]) -> Option<f32> {
    match part {
        [Token::Number(n)] if *n >= 0.0 => Some(*n),
        [Token::Ident(word)] if word.eq_ignore_ascii_case("infinite") => Some(f32::INFINITY),
        _ => None,
    }
}

fn direction(word: &str) -> Option<(bool, bool)> {
    Some(match word {
        "normal" => (false, false),
        "reverse" => (true, false),
        "alternate" => (false, true),
        "alternate-reverse" => (true, true),
        _ => return None,
    })
}

fn fill(word: &str) -> Option<(bool, bool)> {
    Some(match word {
        "none" => (false, false),
        "forwards" => (false, true),
        "backwards" => (true, false),
        "both" => (true, true),
        _ => return None,
    })
}

fn paused(word: &str) -> Option<bool> {
    match word {
        "running" => Some(false),
        "paused" => Some(true),
        _ => None,
    }
}

fn word(part: &[Token]) -> String {
    match part {
        [Token::Ident(word)] => word.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// Sets `transition`, `animation` or one of their parts.
pub(crate) fn set(moves: &mut Option<Rc<Moves>>, name: &str, value: &[Token]) -> Option<()> {
    let (kind, part) = name.split_once('-').unwrap_or((name, ""));
    let list = split_commas(value);
    let mut new = moves.as_deref().cloned().unwrap_or_default();
    fn each<T>(list: &[&[Token]], f: impl Fn(&[Token]) -> Option<T>) -> Option<Vec<T>> {
        list.iter().map(|part| f(trim(part))).collect()
    }
    match part {
        "" => {
            new = Moves::default();
            for one in list {
                let (mut name, mut times) = (None, Vec::new());
                let (mut timing, mut times_over, mut way, mut shows, mut rests) = (None, None, None, None, None);
                for part in components(one) {
                    let word = word(part);
                    if let Some(ms) = time(part).filter(|_| times.len() < 2) {
                        times.push(ms);
                    } else if let Some(t) = Timing::parse(part).filter(|_| timing.is_none()) {
                        timing = Some(t);
                    } else if kind == "transition" {
                        match part {
                            [Token::Ident(_)] if matches!(word.as_str(), "allow-discrete" | "normal") => {}
                            [Token::Ident(_)] if name.is_none() => name = Some(word),
                            _ => return None,
                        }
                    } else if let Some(n) = count(part).filter(|_| times_over.is_none()) {
                        times_over = Some(n);
                    } else if let Some(d) = direction(&word).filter(|_| way.is_none()) {
                        way = Some(d);
                    } else if let Some(p) = paused(&word).filter(|_| rests.is_none()) {
                        rests = Some(p);
                    } else if let Some(f) = fill(&word).filter(|_| shows.is_none() && (word != "none" || name.is_some())) {
                        shows = Some(f);
                    } else {
                        match part {
                            [Token::Ident(own) | Token::Str(own)] if name.is_none() => name = Some(own.clone()),
                            _ => return None,
                        }
                    }
                }
                new.names.push(name.unwrap_or_else(|| if kind == "transition" { "all".into() } else { "none".into() }));
                new.durations.push(times.first().copied().unwrap_or(0.0));
                new.delays.push(times.get(1).copied().unwrap_or(0.0));
                new.timings.push(timing.unwrap_or(Timing::EASE));
                if kind == "animation" {
                    new.counts.push(times_over.unwrap_or(1.0));
                    new.directions.push(way.unwrap_or_default());
                    new.fills.push(shows.unwrap_or_default());
                    new.paused.push(rests.unwrap_or(false));
                }
            }
        }
        "property" | "name" => {
            new.names = each(&list, |p| match p {
                [Token::Ident(name)] if kind == "transition" => Some(name.to_ascii_lowercase()),
                [Token::Ident(name) | Token::Str(name)] => Some(name.clone()),
                _ => None,
            })?
        }
        "duration" => new.durations = each(&list, |p| time(p).filter(|t| *t >= 0.0))?,
        "delay" => new.delays = each(&list, time)?,
        "timing-function" => new.timings = each(&list, Timing::parse)?,
        "iteration-count" if kind == "animation" => new.counts = each(&list, count)?,
        "direction" if kind == "animation" => new.directions = each(&list, |p| direction(&word(p)))?,
        "fill-mode" if kind == "animation" => new.fills = each(&list, |p| fill(&word(p)))?,
        "play-state" if kind == "animation" => new.paused = each(&list, |p| paused(&word(p)))?,
        "behavior" if kind == "transition" => {}
        _ => return None,
    }
    if new.durations.iter().any(|d| *d < 0.0) {
        return None;
    }
    *moves = Some(Rc::new(new));
    Some(())
}

/// When and how often something goes on.
#[derive(Clone, PartialEq, Debug)]
pub struct Spec {
    pub duration: f32,
    pub delay: f32,
    pub timing: Timing,
    pub count: f32,
    pub direction: (bool, bool),
    pub fill: (bool, bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Before,
    /// Which time around this is.
    During(f64),
    After,
}

impl Spec {
    /// Where it is, and how far if it shows.
    fn at(&self, time: f64) -> (Phase, Option<f32>) {
        let (time, duration) = (time - self.delay as f64, self.duration as f64);
        let whole = if duration == 0.0 { 0.0 } else { duration * self.count as f64 };
        let there = |round: f64, part: f64| {
            let back = back_and_forth(self.direction, round);
            Some(if back { 1.0 - part } else { part } as f32)
        };
        if time < 0.0 {
            return (Phase::Before, there(0.0, 0.0).filter(|_| self.fill.0));
        }
        if time >= whole {
            let count = self.count as f64;
            let last = if count.is_finite() { (count.ceil() - 1.0).max(0.0) } else { 0.0 };
            let part = if count.is_finite() { count - last } else { 1.0 };
            return (Phase::After, there(last, part.min(1.0)).filter(|_| self.fill.1));
        }
        let round = (time / duration).floor();
        (Phase::During(round), there(round, time / duration - round))
    }

    fn end(&self) -> f64 {
        self.delay as f64 + if self.duration == 0.0 { 0.0 } else { self.duration as f64 * self.count as f64 }
    }
}

/// Which box: an element, or what CSS puts before or after its content.
pub type Target = (NodeId, Option<PseudoElement>);

struct Frame {
    at: f32,
    timing: Option<Timing>,
    names: Vec<&'static str>,
    /// Only what `names` say counts.
    style: Rc<ComputedStyle>,
}

enum Kind {
    Transition { name: &'static str, from: Rc<ComputedStyle>, to: Rc<ComputedStyle> },
    /// Those with a number are from scripts.
    Animation { name: String, number: Option<u64>, keyframes: Arc<Keyframes>, frames: Vec<Frame>, names: Vec<&'static str> },
}

struct Run {
    kind: Kind,
    spec: Spec,
    start: f64,
    /// It rests at this time of its own.
    held: Option<f64>,
    /// As far as anyone was told.
    phase: Option<Phase>,
}

impl Run {
    fn time(&self, now: f64) -> f64 {
        self.held.unwrap_or(now - self.start)
    }

    fn names(&self) -> &[&'static str] {
        match &self.kind {
            Kind::Transition { name, .. } => std::slice::from_ref(name),
            Kind::Animation { names, .. } => names,
        }
    }

    fn is_over(&self, now: f64) -> bool {
        self.spec.at(self.time(now)).0 == Phase::After
    }

    /// Puts what it does right now into a style.
    fn show(&self, now: f64, out: &mut ComputedStyle) {
        let Some(part) = self.spec.at(self.time(now)).1 else { return };
        match &self.kind {
            Kind::Transition { name, from, to } => mix(name, out, from, to, self.spec.timing.at(part)),
            Kind::Animation { frames, names, .. } => {
                let base = Rc::new(out.clone());
                for name in names {
                    let has = |f: &&Frame| f.names.contains(name);
                    let before = frames.iter().rev().filter(has).find(|f| f.at <= part);
                    let after = frames.iter().filter(has).find(|f| f.at > part || f.at >= 1.0 && part >= 1.0);
                    let (from, a) = before.map_or((0.0, &base), |f| (f.at, &f.style));
                    let (to, b) = after.map_or((1.0, if before.is_some_and(|f| f.at >= 1.0) { a } else { &base }), |f| (f.at, &f.style));
                    let timing = before.and_then(|f| f.timing.as_ref()).unwrap_or(&self.spec.timing);
                    let inside = if to > from { timing.at((part - from) / (to - from)) } else { 1.0 };
                    mix(name, out, a, b, inside);
                }
            }
        }
    }
}

struct Moving {
    /// How it looks at rest.
    base: Rc<ComputedStyle>,
    shown: Rc<ComputedStyle>,
    runs: Vec<Run>,
    seen: u64,
}

/// Something that scripts want to hear about.
#[derive(Clone, PartialEq, Debug)]
pub struct Moved {
    pub target: Target,
    /// `transitionend`, `animationstart` and so on.
    pub kind: &'static str,
    /// The property, or the name of the animation.
    pub name: String,
    /// In milliseconds.
    pub elapsed: f32,
}

/// One that a script has begun.
struct Asked {
    number: u64,
    keyframes: Arc<Keyframes>,
    spec: Spec,
    start: f64,
    held: Option<f64>,
}

/// Pages can ask for any number of these.
const MAX_MOVING: usize = 10_000;
const MAX_FRAMES: usize = 50_000;
/// How long until the next picture.
const STEP: f64 = 16.0;

#[derive(Default)]
pub struct Motion {
    now: f64,
    targets: FastMap<Target, Moving>,
    asked: FastMap<NodeId, Vec<Asked>>,
    events: Vec<Moved>,
    /// Which time around the cascade is.
    round: u64,
    frames: usize,
    /// The page is still being put together, so that no change is meant to be seen.
    quiet: bool,
}

/// What an element is worked out from.
pub(crate) struct Around<'a> {
    pub parent: &'a ComputedStyle,
    pub rem: f32,
    pub width: f32,
    pub height: f32,
    pub element: &'a Element,
    pub keyframes: &'a FastMap<&'a str, &'a Arc<Keyframes>>,
}

fn tell(events: &mut Vec<Moved>, target: Target, run: &mut Run, now: f64) {
    let phase = run.spec.at(run.time(now)).0;
    let (what, name) = match &run.kind {
        Kind::Transition { name, .. } => (["transitionrun", "transitionstart", "", "transitionend"], name.to_string()),
        Kind::Animation { name, number: None, .. } => (["", "animationstart", "animationiteration", "animationend"], name.clone()),
        Kind::Animation { .. } => {
            run.phase = Some(phase);
            return;
        }
    };
    let old = run.phase.replace(phase);
    if old == Some(phase) || events.len() >= MAX_MOVING {
        return;
    }
    let mut say = |i: usize, elapsed: f32| {
        if !what[i].is_empty() {
            events.push(Moved { target, kind: what[i], name: name.clone(), elapsed });
        }
    };
    if old.is_none() {
        say(0, 0.0);
    }
    let had_begun = matches!(old, Some(Phase::During(_) | Phase::After));
    if !had_begun && phase != Phase::Before {
        say(1, (-run.spec.delay).max(0.0));
    }
    match phase {
        Phase::During(round) if had_begun => say(2, round as f32 * run.spec.duration),
        Phase::After if old != Some(Phase::After) => say(3, (run.spec.end() - run.spec.delay as f64) as f32),
        _ => {}
    }
}

fn frames_of(keyframes: &Keyframes, base: &ComputedStyle, around: &Around) -> Vec<Frame> {
    // Nothing but what the values can refer to, as there can be many of these.
    let mut plain = ComputedStyle::inheriting(around.parent);
    (plain.color, plain.font_size, plain.rtl, plain.custom) = (base.color, base.font_size, base.rtl, base.custom.clone());
    plain.font_family = base.font_family.clone();
    let cx = Context { parent: around.parent, rem: around.rem, width: around.width, height: around.height, element: Some(around.element) };
    let frame = |(at, declarations): &(f32, Vec<Declaration>)| {
        let mut style = plain.clone();
        let (mut names, mut timing) = (Vec::new(), None);
        for first in [true, false] {
            for d in declarations.iter().filter(|d| comes_first(&d.name) == first && !d.important) {
                if d.name == "animation-timing-function" {
                    timing = Timing::parse(&d.value);
                    continue;
                }
                let replaced = if has_variables(&d.value) { substitute(&d.value, &base.custom) } else { None };
                let value = replaced.as_deref().unwrap_or(&d.value);
                let own = longhands(&d.name);
                if !own.is_empty() && apply(&mut style, &d.name, trim(value), &cx).is_some() {
                    names.extend(own.into_iter().filter(|n| !names.contains(n)).collect::<Vec<_>>());
                }
            }
        }
        Frame { at: *at, timing, names, style: Rc::new(style) }
    };
    keyframes.frames.iter().map(frame).collect()
}

fn is_inherited(name: &str) -> bool {
    one_of(name, &["color", "font-size", "letter-spacing", "line-height", "text-indent", "visibility", "font-weight"]) || is_shape(name)
}

fn is_shape(name: &str) -> bool {
    name.starts_with("stroke") || name.starts_with("fill")
}

/// Whether a change of it moves nothing else on the page, and shows on this box alone.
fn is_paint(name: &str) -> bool {
    turns(name) || one_of(name, &["opacity", "background-color", "background-position", "box-shadow"]) || name.starts_with("border-") && name.ends_with("-color")
}

fn turns(name: &str) -> bool {
    one_of(name, &["transform", "translate", "rotate", "scale", "transform-origin"])
}

fn compose(base: &Rc<ComputedStyle>, runs: &[Run], now: f64) -> Rc<ComputedStyle> {
    let shows = |r: &&Run| r.spec.at(r.time(now)).1.is_some();
    if !runs.iter().any(|r| shows(&r)) {
        return base.clone();
    }
    let mut out = (**base).clone();
    for run in runs.iter().filter(shows) {
        run.show(now, &mut out);
        out.moving |= !run.is_over(now) && run.names().iter().any(|n| turns(n));
    }
    Rc::new(out)
}

impl Motion {
    pub fn is_idle(&self) -> bool {
        self.targets.is_empty() && self.asked.is_empty()
    }

    /// Whether something moves at an element, or was asked to.
    pub(crate) fn knows(&self, node: NodeId) -> bool {
        !self.is_idle() && (self.asked.contains_key(&node) || [None, Some(PseudoElement::Before), Some(PseudoElement::After)].iter().any(|&p| self.targets.contains_key(&(node, p))))
    }

    /// To be called before styles are worked out: what time it is, and whether changes from here
    /// on are not to be seen.
    pub fn begin(&mut self, now: f64, quiet: bool) {
        self.now = self.now.max(now);
        self.quiet = quiet;
        self.round += 1;
        self.frames = 0;
    }

    /// What happened since the last time.
    pub fn take_events(&mut self) -> Vec<Moved> {
        std::mem::take(&mut self.events)
    }

    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    /// Has a script begin something, or change it. The styles have to be worked out after that.
    pub fn ask(&mut self, node: NodeId, number: u64, keyframes: Option<Keyframes>, spec: Spec, start: f64, held: Option<f64>) {
        let all: usize = self.asked.values().map(Vec::len).sum();
        let list = self.asked.entry(node).or_default();
        match (list.iter_mut().find(|a| a.number == number), keyframes) {
            (Some(known), new) => {
                (known.spec, known.start, known.held) = (spec, start, held);
                if let Some(new) = new {
                    known.keyframes = Arc::new(new);
                }
            }
            (None, Some(new)) if all < MAX_MOVING => list.push(Asked { number, keyframes: Arc::new(new), spec, start, held }),
            _ => {}
        }
    }

    pub fn forget(&mut self, node: NodeId, number: u64) {
        if let Some(list) = self.asked.get_mut(&node) {
            list.retain(|a| a.number != number);
            if list.is_empty() {
                self.asked.remove(&node);
            }
        }
    }

    /// What stylesheets have going on at an element: the name, and in how many milliseconds it
    /// is over, if ever.
    pub fn going_on(&self, node: NodeId) -> Vec<(String, f64)> {
        let runs = self.targets.get(&(node, None)).map(|t| t.runs.as_slice()).unwrap_or_default();
        runs.iter()
            .filter(|r| !r.is_over(self.now) && !matches!(r.kind, Kind::Animation { number: Some(_), .. }))
            .map(|r| match &r.kind {
                Kind::Transition { name, .. } => (name.to_string(), r.spec.end() - r.time(self.now)),
                Kind::Animation { name, .. } => (name.clone(), r.spec.end() - r.time(self.now)),
            })
            .collect()
    }

    /// Takes in how a box looks at rest, and gives how it looks now if that is something else,
    /// and whether what is inside it takes over some of that.
    pub(crate) fn visit(&mut self, target: Target, before: Option<&Rc<ComputedStyle>>, base: &Rc<ComputedStyle>, around: &Around) -> Option<(Rc<ComputedStyle>, bool)> {
        let known = self.targets.contains_key(&target);
        let asked = target.1.is_none() && self.asked.contains_key(&target.0);
        if !known && !asked && base.transition.is_none() && base.animation.is_none() || base.display == Display::None {
            return None;
        }
        let now = self.now;
        let crowded = self.targets.len() >= MAX_MOVING && !known;
        if crowded {
            return None;
        }
        let mut old = self.targets.remove(&target);
        let mut runs = old.as_mut().map(|o| std::mem::take(&mut o.runs)).unwrap_or_default();
        let old = old.map(|o| (o.base, o.shown)).or_else(|| before.map(|b| (b.clone(), b.clone())));
        let same_base = old.as_ref().is_some_and(|o| Rc::ptr_eq(&o.0, base));

        // Transitions: from what it was, or is on its way to, to what it is to be.
        if let Some((was, shown)) = old.as_ref().filter(|o| !same_base && !self.quiet && o.0.display != Display::None) {
            let empty = Moves::default();
            let moves = base.transition.as_deref().unwrap_or(&empty);
            // Later ones win.
            let mut chosen: Vec<(&'static str, usize)> = Vec::new();
            for (i, name) in moves.names.iter().enumerate() {
                let spec = moves.spec(i);
                let takes_time = spec.duration.max(0.0) + spec.delay > 0.0;
                let list = if name == "all" { MIXED.to_vec() } else if name == "none" { Vec::new() } else { longhands(name) };
                for one in list {
                    chosen.retain(|c| c.0 != one);
                    if takes_time {
                        chosen.push((one, i));
                    }
                }
            }
            runs.retain(|r| match &r.kind {
                Kind::Transition { name, .. } if !chosen.iter().any(|c| c.0 == *name) => {
                    self.events.push(Moved { target, kind: "transitioncancel", name: name.to_string(), elapsed: 0.0 });
                    false
                }
                _ => true,
            });
            for (name, i) in chosen {
                let running = runs.iter().position(|r| matches!(&r.kind, Kind::Transition { name: n, .. } if *n == name));
                let heads_there = running.is_some_and(|r| matches!(&runs[r].kind, Kind::Transition { to, .. } if !differs(name, to, base)));
                if heads_there || running.is_none() && !differs(name, was, base) {
                    continue;
                }
                if !differs(name, shown, base) || !can_mix(name, shown, base) {
                    if let Some(r) = running {
                        runs.remove(r);
                    }
                    continue;
                }
                let mut spec = Spec { count: 1.0, direction: (false, false), fill: (true, false), ..moves.spec(i) };
                if let Some(r) = running {
                    let run = runs.remove(r);
                    // Going back takes only as long as it took to get here.
                    if let (Kind::Transition { from, .. }, Some(part)) = (&run.kind, run.spec.at(run.time(now)).1)
                        && !differs(name, from, base)
                    {
                        spec.duration *= run.spec.timing.at(part).clamp(0.0, 1.0);
                    }
                }
                let kind = Kind::Transition { name, from: shown.clone(), to: base.clone() };
                runs.push(Run { kind, spec, start: now, held: None, phase: None });
            }
        }

        // Animations: those that go on keep their time.
        let mut kept: Vec<Run> = Vec::new();
        let mut rest: Vec<Run> = Vec::new();
        for run in runs {
            if matches!(run.kind, Kind::Transition { .. }) { kept.push(run) } else { rest.push(run) }
        }
        let mut wanted: Vec<(String, Option<u64>, Arc<Keyframes>, Spec, f64, Option<Option<f64>>, bool)> = Vec::new();
        if let Some(moves) = &base.animation {
            for (i, name) in moves.names.iter().enumerate().take(100) {
                if let Some(keyframes) = around.keyframes.get(name.as_str()) {
                    wanted.push((name.clone(), None, (*keyframes).clone(), moves.spec(i), now, None, moves.paused(i)));
                }
            }
        }
        if asked {
            for a in &self.asked[&target.0] {
                wanted.push((String::new(), Some(a.number), a.keyframes.clone(), a.spec.clone(), a.start, Some(a.held), false));
            }
        }
        for (name, number, keyframes, spec, start, held, rests) in wanted {
            let same = |r: &Run| matches!(&r.kind, Kind::Animation { name: n, number: i, .. } if *n == name && *i == number);
            let run = rest.iter().position(same).map(|i| rest.remove(i));
            let (mut start, was_held, phase, mut frames) = match run {
                Some(Run { kind: Kind::Animation { keyframes: k, frames, .. }, start, held, phase, .. }) => {
                    (start, held, phase, Some(frames).filter(|_| same_base && Arc::ptr_eq(&k, &keyframes)))
                }
                _ => (start, None, None, None),
            };
            if frames.is_none() && self.frames + keyframes.frames.len() <= MAX_FRAMES {
                self.frames += keyframes.frames.len();
                frames = Some(frames_of(&keyframes, base, around));
            }
            let held = match held {
                Some(held) => {
                    start = self.asked[&target.0].iter().find(|a| Some(a.number) == number).map_or(start, |a| a.start);
                    held
                }
                None if rests => was_held.or(Some(now - start)),
                None => {
                    if let Some(at) = was_held {
                        start = now - at;
                    }
                    None
                }
            };
            let frames = frames.unwrap_or_default();
            let mut names: Vec<&'static str> = Vec::new();
            for name in frames.iter().flat_map(|f| &f.names) {
                if !names.contains(name) {
                    names.push(name);
                }
            }
            kept.push(Run { kind: Kind::Animation { name, number, keyframes, frames, names }, spec, start, held, phase });
        }
        for run in rest {
            if let Kind::Animation { name, number: None, .. } = run.kind
                && run.phase != Some(Phase::After)
            {
                self.events.push(Moved { target, kind: "animationcancel", name, elapsed: 0.0 });
            }
        }
        let mut runs = kept;
        for run in &mut runs {
            tell(&mut self.events, target, run, now);
        }
        runs.retain(|r| !(matches!(r.kind, Kind::Transition { .. }) && r.is_over(now)));
        if runs.is_empty() {
            return None;
        }
        let shown = compose(base, &runs, now);
        let inside = runs.iter().any(|r| r.names().iter().any(|n| is_inherited(n)));
        self.targets.insert(target, Moving { base: base.clone(), shown: shown.clone(), runs, seen: self.round });
        (!Rc::ptr_eq(&shown, base)).then_some((shown, inside))
    }

    /// To be called once all styles are worked out: what is not there any more has stopped.
    pub(crate) fn finish(&mut self) {
        let round = self.round;
        let events = &mut self.events;
        self.targets.retain(|target, moving| {
            if moving.seen == round {
                return true;
            }
            for run in &moving.runs {
                let (kind, name) = match &run.kind {
                    Kind::Transition { name, .. } => ("transitioncancel", name.to_string()),
                    Kind::Animation { name, number: None, .. } if run.phase != Some(Phase::After) => ("animationcancel", name.clone()),
                    _ => continue,
                };
                events.push(Moved { target: *target, kind, name, elapsed: 0.0 });
            }
            false
        });
    }

    /// Goes on without working out all styles again. Gives the styles that were replaced and what
    /// is in their place. None if all has to be worked out after all.
    pub fn tick(&mut self, now: f64, styles: &mut Styles) -> Option<Vec<(Rc<ComputedStyle>, Rc<ComputedStyle>)>> {
        self.now = self.now.max(now);
        let now = self.now;
        let mut out = Vec::new();
        for (target, moving) in &mut self.targets {
            let shown = compose(&moving.base, &moving.runs, now);
            let turned = |r: &Run| r.phase.map(|p| std::mem::discriminant(&p)) != Some(std::mem::discriminant(&r.spec.at(r.time(now)).0));
            let changed = |r: &Run| r.names().iter().all(|n| is_paint(n) || !differs(n, &moving.shown, &shown));
            if moving.runs.iter().any(turned) || !moving.runs.iter().all(changed) {
                return None;
            }
            for run in &mut moving.runs {
                tell(&mut self.events, *target, run, now);
            }
            if *shown != *moving.shown {
                styles.put(*target, shown.clone());
                out.push((std::mem::replace(&mut moving.shown, shown.clone()), shown));
            }
        }
        Some(out)
    }

    /// When there is something new to see.
    pub fn next(&self) -> Option<f64> {
        let times = self.targets.values().flat_map(|t| &t.runs).filter(|r| r.held.is_none()).filter_map(|r| match r.spec.at(r.time(self.now)).0 {
            Phase::Before => Some((r.start + r.spec.delay as f64).max(self.now + 1.0)),
            Phase::During(_) => Some((self.now + STEP).min((r.start + r.spec.end()).max(self.now + 1.0))),
            Phase::After => None,
        });
        times.reduce(f64::min)
    }
}
