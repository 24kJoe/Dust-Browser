//! Transitions and animations, on a clock that the tests set.

use dust_css::*;
use dust_html::{Document, NodeId};

struct Scene {
    doc: Document,
    sheet: Stylesheet,
    motion: Motion,
    memory: Memory,
    styles: Option<Styles>,
}

impl Scene {
    fn new(css: &str, html: &str) -> Self {
        let mut s = Self { doc: dust_html::parse(html), sheet: parse_stylesheet(css, &str::to_string), motion: Motion::default(), memory: Memory::default(), styles: None };
        s.at(0.0);
        s
    }

    /// Works out all styles anew.
    fn at(&mut self, now: f64) {
        self.motion.begin(now, false);
        let cascade = Cascade::new(&[&self.sheet], Environment::default());
        self.styles = Some(cascade.compute_moving(&self.doc, &[], &mut self.memory, &mut self.motion, self.styles.as_ref()));
    }

    /// Only goes on, if that is enough; otherwise like `at`.
    fn go(&mut self, now: f64) -> bool {
        let quick = self.motion.tick(now, self.styles.as_mut().unwrap()).is_some();
        if !quick {
            self.at(now);
        }
        quick
    }

    fn node(&self, id: &str) -> NodeId {
        self.doc.by_id(id).unwrap()
    }

    fn of(&self, id: &str) -> &ComputedStyle {
        self.styles.as_ref().unwrap().get(self.node(id)).unwrap()
    }

    fn class(&mut self, id: &str, class: &str, now: f64) {
        let node = self.node(id);
        self.doc.set_attr(node, "class", class);
        self.at(now);
    }

    fn events(&mut self) -> String {
        self.motion.take_events().iter().map(|e| format!("{} {} {}", e.kind, e.name, e.elapsed)).collect::<Vec<_>>().join(", ")
    }
}

#[test]
fn transitions_go_from_old_to_new() {
    let mut s = Scene::new("#a { opacity: 0; width: 10px; transition: opacity 100ms linear 50ms, width 100ms linear } #a.on { opacity: 1; width: 30px; height: 7px }", "<p id=a>");
    assert_eq!((s.of("a").opacity, s.motion.next(), s.events().as_str()), (0.0, None, ""), "nothing moves at first");
    s.class("a", "on", 1000.0);
    assert_eq!((s.of("a").opacity, &s.of("a").width, &s.of("a").height), (0.0, &Length::Px(10.0), &Length::Px(7.0)));
    assert_eq!(s.motion.next(), Some(1016.0));
    s.go(1050.0);
    assert_eq!((s.of("a").opacity, &s.of("a").width), (0.0, &Length::Px(20.0)));
    s.go(1100.0);
    assert_eq!((s.of("a").opacity, &s.of("a").width), (0.5, &Length::Px(30.0)));
    assert_eq!(s.events(), "transitionrun opacity 0, transitionrun width 0, transitionstart width 0, transitionstart opacity 0, transitionend width 100");
    assert!(s.go(1125.0), "opacity alone needs no new layout");
    assert_eq!(s.of("a").opacity, 0.75);
    s.go(1150.0);
    assert_eq!((s.of("a").opacity, s.motion.next(), s.motion.is_idle()), (1.0, None, true));
    assert_eq!(s.events(), "transitionend opacity 100");
}

#[test]
fn transitions_turn_around() {
    let mut s = Scene::new("#a { margin-left: 0; transition: all 100ms linear } #a.on { margin-left: 100px }", "<p id=a>");
    s.class("a", "on", 0.0);
    s.go(40.0);
    assert_eq!(s.of("a").margin.left, Length::Px(40.0));
    // Back from where it is, in the time it took to get there.
    s.class("a", "", 40.0);
    assert_eq!(s.of("a").margin.left, Length::Px(40.0));
    s.go(60.0);
    assert_eq!(s.of("a").margin.left, Length::Px(20.0));
    s.go(80.0);
    assert_eq!((&s.of("a").margin.left, s.motion.is_idle()), (&Length::Px(0.0), true));
}

#[test]
fn what_has_no_way_in_between_jumps() {
    let mut s = Scene::new("p { transition: all 1s } #a { height: 0 } #a.on { height: auto } #b { display: none; opacity: 0 } #b.on { display: block; opacity: 1 }", "<p id=a><p id=b>");
    s.class("a", "on", 0.0);
    s.class("b", "on", 0.0);
    assert_eq!((&s.of("a").height, s.of("b").opacity, s.motion.next()), (&Length::Auto, 1.0, None));
}

#[test]
fn animations_follow_their_keyframes() {
    let css = "@keyframes go { from { left: 0; opacity: .5 } 50% { left: 100px; animation-timing-function: steps(2) } to { left: 200px } }
        #a { left: 7px; opacity: 1; animation: go 1s linear .5s 2 alternate }
        #b { animation: go 1s infinite } #c { animation: nothing 1s } @media print { @keyframes go { from { left: 5px } } }";
    let mut s = Scene::new(css, "<p id=a><p id=c>");
    assert_eq!((s.of("a").inset.left.clone(), s.motion.next(), s.events().as_str()), (Length::Px(7.0), Some(500.0), ""));
    let mut left = |now: f64| {
        s.go(now);
        let Length::Px(px) = s.of("a").inset.left else { panic!() };
        (px, s.of("a").opacity)
    };
    assert_eq!(left(750.0), (50.0, 0.625));
    assert_eq!(left(1200.0), (100.0, 0.85));
    assert_eq!(left(1260.0).0, 150.0);
    assert_eq!(left(1750.0).0, 150.0, "back again");
    assert_eq!(left(2250.0).0, 50.0);
    assert_eq!(left(2500.0), (7.0, 1.0));
    assert_eq!(s.events(), "animationstart go 0, animationiteration go 1000, animationend go 2000");
    assert_eq!(s.motion.next(), None);
}

#[test]
fn animations_can_stay_rest_and_go() {
    let css = "@keyframes in { from { transform: translateX(10px) } } @keyframes out { to { opacity: 0; visibility: hidden } }
        #a { animation: in 100ms linear } #a.rest { animation-play-state: paused } #a.out { animation: out 100ms linear both }";
    let mut s = Scene::new(css, "<div id=a><p id=b></div>");
    let at = |s: &Scene| (s.of("a").shift(0.0, 0.0), s.of("a").transform.clone());
    s.go(50.0);
    assert_eq!(at(&s), (None, vec![Step::Move(Length::Px(5.0), Length::Px(0.0))]), "drawing moves it, not the layout");
    s.class("a", "rest", 50.0);
    s.go(500.0);
    assert_eq!((at(&s).1, s.motion.next()), (vec![Step::Move(Length::Px(5.0), Length::Px(0.0))], None));
    s.class("a", "", 500.0);
    s.go(525.0);
    assert_eq!(at(&s).1, vec![Step::Move(Length::Px(2.5), Length::Px(0.0))]);
    s.class("a", "out", 530.0);
    assert_eq!(s.events(), "animationstart in 0, animationcancel in 0, animationstart out 0");
    s.go(580.0);
    assert_eq!((s.of("a").opacity, s.of("b").visible), (0.5, true));
    s.go(700.0);
    assert_eq!((s.of("a").opacity, s.of("b").visible, s.motion.next()), (0.0, false, None), "it stays, for what is inside too");
    let a = s.node("a");
    s.doc.set_attr(a, "style", "display: none");
    s.at(800.0);
    assert!(s.motion.is_idle());
}

#[test]
fn between_transforms() {
    let mut s = Scene::new("#a { transition: transform 100ms linear; transform: none } #a.b { transform: translate(-50%, 10px) rotate(90deg) } #a.c { transform: scale(2) } #a.d { transform: rotate(90deg) scale(2) }", "<p id=a>");
    s.class("a", "b", 0.0);
    s.go(50.0);
    assert_eq!(s.of("a").transform, [Step::Move(Length::Percent(-25.0), Length::Px(5.0)), Step::Rotate(45.0)]);
    s.go(200.0);
    s.class("a", "", 200.0);
    s.go(400.0);
    s.class("a", "c", 400.0);
    s.go(600.0);
    s.class("a", "d", 600.0);
    s.go(650.0);
    let [Step::Matrix(m)] = &s.of("a").transform[..] else { panic!("{:?}", s.of("a").transform) };
    let half = 2f32.sqrt();
    assert!(m.iter().zip([half, half, -half, half, 0.0, 0.0]).all(|(a, b)| (a - b).abs() < 1e-3), "{m:?}");
}

#[test]
fn curves() {
    let at = |css: &str, t: f32| {
        let tokens = tokenize(css);
        Timing::parse(&tokens).unwrap_or_else(|| panic!("{css}")).at(t)
    };
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.005, "{a} is not {b}");
    near(at("ease", 0.5), 0.802);
    near(at("ease-in", 0.5), 0.315);
    near(at("ease-in-out", 0.5), 0.5);
    near(at("cubic-bezier(.34, 1.56, .64, 1)", 0.6), 1.0966);
    assert_eq!([0.0, 0.3, 0.5, 1.0].map(|t| at("steps(4)", t)), [0.0, 0.25, 0.5, 1.0]);
    assert_eq!([0.0, 0.3, 0.9].map(|t| at("steps(2, start)", t)), [0.5, 0.5, 1.0]);
    assert_eq!([0.0, 0.5, 1.0].map(|t| at("steps(2, jump-none)", t)), [0.0, 1.0, 1.0]);
    assert_eq!([0.0, 0.25, 0.5, 1.0].map(|t| at("linear(0, .5 50%, 1)", t)), [0.0, 0.25, 0.5, 1.0]);
    assert_eq!([0.25, 0.5, 0.75].map(|t| at("linear(0, 1, 0, 1, 0)", t)), [1.0, 0.0, 1.0]);
    for bad in ["cubic-bezier(2, 0, 0, 1)", "steps(0)", "linear(1)", "linear()", "fast"] {
        assert!(Timing::parse(&tokenize(bad)).is_none(), "{bad}");
    }
}

#[test]
fn nonsense_and_masses() {
    let moves = |css: &str| {
        let s = Scene::new(&format!("#a {{ {css} }}"), "<p id=a>");
        let a = s.of("a").clone();
        a.transition.or(a.animation)
    };
    assert_eq!(moves("transition: opacity 1s 2s 3s"), None);
    assert_eq!(moves("transition: opacity -1s"), None);
    assert_eq!(moves("animation-duration: 5"), None);
    let m = moves("animation: spin 1s linear infinite, 'my own' .2s reverse both paused").unwrap();
    assert_eq!((m.names.join("|"), &m.counts, &m.paused), ("spin|my own".into(), &vec![f32::INFINITY, 1.0], &vec![false, true]));
    // More than anyone needs does no harm.
    let frames: String = (0..=100).map(|i| format!("{i}% {{ opacity: .{i} }}")).collect();
    let mut s = Scene::new(&format!("@keyframes many {{ {frames} }} p {{ animation: many 1s infinite }}"), &"<p>x".repeat(12_000));
    for now in [10.0, 20.0, 30.0] {
        s.go(now);
    }
    assert!(s.events().len() < 1 << 20);
    for css in ["@keyframes", "@keyframes a", "@keyframes {", "@keyframes a {", "@keyframes a { from", "@keyframes a { from {", "@keyframes a { 5% , { x", "@keyframes a { } }"] {
        parse_stylesheet(css, &str::to_string);
    }
}
