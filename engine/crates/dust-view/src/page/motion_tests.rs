use std::rc::Rc;

use dust_layout::FixedMeasure;
use dust_net::Url;

use super::super::{Page, Stale, Surroundings};
use super::*;

fn page(html: &str) -> Page {
    let html = format!("<!DOCTYPE html><style>* {{ margin: 0 }} div {{ width: 40px; height: 10px }}</style><body>{html}");
    let mut page = Page::with_scripts(&html, Url::parse("https://moves.test/").unwrap(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    page.start_scripts(Surroundings { history: 1, ..Surroundings::default() });
    page.finish_loading();
    page.update();
    page
}

/// Sets the clock of the page ahead, and lets it do what is due then.
fn after(page: &mut Page, ms: u64) {
    page.born -= Duration::from_millis(ms);
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(1));
        page.run_timers();
        page.update();
    }
}

fn log(page: &mut Page) -> String {
    page.take_log().into_iter().map(|(level, text)| if level == "log" { text } else { format!("{level}: {text}") }).collect::<Vec<_>>().join("|")
}

#[test]
fn spinning_only_draws() {
    let mut p = page("<style>@keyframes spin { to { transform: rotate(360deg) } } div { animation: spin 60s linear infinite } i::after { content: 'x'; animation: spin 60s infinite }</style><div id=a></div><i>y</i>");
    let first = format!("{:?}", p.list.commands);
    p.born -= Duration::from_secs(10);
    p.animate();
    assert!(p.stale == Stale::Drawing);
    p.update();
    assert_ne!(format!("{:?}", p.list.commands), first);
    // Nobody looks: then once in a while will do.
    p.set_in_sight(false);
    assert!(p.motion_wake().unwrap() > Instant::now() + Duration::from_millis(500));
}

#[test]
fn scripts_hear_about_it() {
    let mut p = page(
        "<style>#a { transition: height 1s linear } #a.on { height: 30px } @keyframes in { from { opacity: 0 } }</style><div id=a></div>
        <script>
        for (const k of ['transitionend', 'animationend']) document.addEventListener(k, (e) => console.log(e.type, e.target.id, e.propertyName || e.animationName, e.elapsedTime, e instanceof TransitionEvent));
        console.log(getComputedStyle(a).transitionDuration, getComputedStyle(a).transitionProperty);
        a.offsetHeight; a.className = 'on';
        console.log(a.offsetHeight, a.getAnimations().length);
        Promise.all(a.getAnimations().map((x) => x.finished)).then(() => console.log('over'));
        </script>",
    );
    assert_eq!(log(&mut p), "1s height|10 1");
    after(&mut p, 1100);
    let said = log(&mut p);
    assert!(said.contains("transitionend a height 1 true"), "{said}");
}

#[test]
fn elements_animate() {
    let mut p = page(
        "<div id=a></div><div id=b></div><script>
        const x = a.animate([{ opacity: 0, marginLeft: '0px' }, { opacity: 1, marginLeft: '100px' }], { duration: 10000, easing: 'linear', fill: 'forwards' });
        const y = b.animate({ width: ['0px', '100px'] }, 10000);
        x.pause(); x.currentTime = 2500; y.pause(); y.currentTime = 5000;
        const left = (e) => getComputedStyle(e).marginLeft + ' ' + getComputedStyle(e).width + ' ' + getComputedStyle(e).opacity;
        console.log(left(a)); console.log(left(b)); console.log(x.playState, a.getAnimations().length, document.getAnimations().length);
        x.onfinish = (e) => console.log('finish', e.currentTime, left(a));
        x.finished.then((z) => console.log(z === x, x.playState));
        x.finish(); y.cancel();
        y.finished.catch(() => {});
        console.log(left(b), y.playState);
        try { a.animate({}, { duration: -1 }) } catch (e) { console.log(e.name) }
        </script>",
    );
    after(&mut p, 0);
    assert_eq!(log(&mut p), "25px 40px 0.25|0px 50px 1|paused 1 2|0px 40px 1 idle|TypeError|true finished|finish 10000 100px 40px 1");
}

#[test]
fn nothing_moves_while_style_sheets_come_in() {
    let mut p = page("<style>div { transition: height 5s }</style><div id=a></div>");
    p.unsettled = true;
    let a = p.doc.by_id("a").unwrap();
    p.doc.set_attr(a, "style", "height: 90px");
    p.update();
    assert!(p.motion.is_idle());
}
