//! Real views in a real window that is never shown, against a small server on this computer.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::rc::Rc;
use std::time::{Duration, Instant};

use dust_view::{Bounds, DustView, Event, HWND, Source, Url, snapshot};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const BOUNDS: Bounds = Bounds { x: 0, y: 0, width: 400, height: 300 };

/// Serves a few pages until the test program ends. Gives its address.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            std::thread::spawn(move || {
                let mut head = Vec::new();
                let mut byte = [0];
                while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n > 0) {
                    head.push(byte[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let length = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse().unwrap())).unwrap_or(0);
                let mut sent = vec![0; length];
                let _ = stream.read_exact(&mut sent);
                static TIMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                let answer = format!("<title>{} {}</title>", String::from_utf8_lossy(&sent), TIMES.load(std::sync::atomic::Ordering::SeqCst) + 1);
                let path = head.split(' ').nth(1).unwrap_or("/");
                let (status, kind, body) = match path {
                    "/a" => ("200 OK", "text/html", "<title>A</title><link rel=stylesheet href=/slow.css><body><a href=/b id=link>to b</a><p id=far>far</p>"),
                    "/b" => ("200 OK", "text/html", "<title>B</title><p>This is b</p>"),
                    "/slow.css" => {
                        std::thread::sleep(Duration::from_millis(100));
                        ("200 OK", "text/css", "body { margin: 0 } a { display: block; height: 50px } p { margin-top: 2000px }")
                    }
                    "/slow" => {
                        std::thread::sleep(Duration::from_millis(600));
                        ("200 OK", "text/html", "<title>Slow</title>")
                    }
                    "/form" => ("200 OK", "text/html", "<title>Form</title><style>* { margin: 0 } input { display: block; width: 100px; height: 20px }</style><form method=post action=/save><input name=t><input type=submit value=go></form>"),
                    "/save" => {
                        TIMES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        ("200 OK", "text/html", answer.as_str())
                    }
                    "/script" | "/pushed" => ("200 OK", "text/html", SCRIPTED),
                    "/data" => ("200 OK", "application/json", "{\"n\": 42}"),
                    "/moved" => ("302 Found\r\nLocation: /b", "text/html", ""),
                    _ => ("404 Not Found", "text/html", "<title>Missing</title>"),
                };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
    address
}

/// Everything that happens ends up in the title.
const SCRIPTED: &str = "<title>start</title><style>* { margin: 0 } body > * { display: block; width: 100px; height: 20px }</style>
<button id=b>b</button><input id=i><a id=l href=/b>l</a><button id=f>f</button><button id=p>p</button><button id=o>o</button><div id=d>d</div>
<script>
const say = (...a) => document.title += ' ' + a.join(':');
b.onclick = e => say('click', e.detail);
b.ondblclick = () => say('dbl');
i.onkeydown = e => { say(e.key, e.code); if (e.key === 'Enter') e.preventDefault() };
i.oninput = () => say('input', i.value);
i.onchange = () => say('change');
f.onclick = async () => say('data', (await (await fetch('/data')).json()).n);
p.onclick = () => { history.pushState({ at: 1 }, '', '/pushed'); say(location.pathname) };
onpopstate = e => say('pop', JSON.stringify(e.state), location.pathname);
o.onclick = () => window.open('/b');
d.onmousedown = e => { e.preventDefault(); say('held') };
d.onclick = () => { location.href = '/b' };
d.onwheel = e => { say('wheel', e.deltaY); e.preventDefault() };
setTimeout(() => { say('timer'); console.log('hello'); window.open('/never') }, 20);
</script>";

struct Setup {
    window: HWND,
    view: DustView,
    events: Rc<RefCell<Vec<Event>>>,
}

fn window() -> HWND {
    unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_OVERLAPPEDWINDOW, 0, 0, 500, 400, None, None, None, None).unwrap() }
}

fn setup() -> Setup {
    let window = window();
    let view = DustView::new(window, BOUNDS).unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    view.on_event(move |_, event| log.borrow_mut().push(event));
    Setup { window, view, events }
}

/// Runs the message loop until something is so.
fn wait(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(10), "waited too long for {what}");
        pump();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn pump() {
    let mut message = MSG::default();
    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
        unsafe { DispatchMessageW(&message) };
    }
}

impl Setup {
    fn load(&self, url: &str) {
        assert!(self.view.navigate(url));
        self.finish();
    }

    fn finish(&self) {
        wait("the page", || !self.view.is_loading());
    }

    fn send(&self, message: u32, wparam: usize, x: i32, y: i32) {
        // Places are in device pixels; the test counts in those of CSS.
        let scale = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(self.view.hwnd()) } as i32;
        let (x, y) = (x * scale / 96, y * scale / 96);
        unsafe { SendMessageW(self.view.hwnd(), message, Some(WPARAM(wparam)), Some(LPARAM(((y << 16) | (x & 0xffff)) as isize))) };
    }

    fn click(&self, x: i32, y: i32) {
        self.send(WM_LBUTTONDOWN, 1, x, y);
        self.send(WM_LBUTTONUP, 0, x, y);
    }

    fn take(&self) -> Vec<Event> {
        std::mem::take(&mut self.events.borrow_mut())
    }
}

#[test]
fn links_history_and_scrolling() {
    let site = server();
    let s = setup();
    s.load(&format!("{site}/a"));
    let a = format!("{site}/a");
    assert_eq!(s.take(), [Event::Started(a.clone()), Event::AddressChanged(a.clone()), Event::TitleChanged("A".into()), Event::Finished]);
    assert!(!s.view.can_go_back() && !s.view.can_go_forward());

    s.view.scroll_to(0.0, 30.0);
    s.send(WM_MOUSEMOVE, 0, 10, 10);
    assert_eq!(s.take(), [Event::LinkHovered(Some(format!("{site}/b")))]);
    s.click(10, 10);
    s.finish();
    assert_eq!((s.view.title().as_str(), s.view.url()), ("B", Some(format!("{site}/b"))));
    assert_eq!(s.view.scroll_position(), (0.0, 0.0));

    assert!(s.view.back());
    s.finish();
    assert_eq!((s.view.title().as_str(), s.view.scroll_position()), ("A", (0.0, 30.0)));
    assert!(!s.view.can_go_back() && s.view.can_go_forward());
    assert!(!s.view.back());

    // Within the page, nothing is loaded.
    s.take();
    s.view.navigate(&format!("{site}/a#far"));
    assert_eq!(s.take(), [Event::AddressChanged(format!("{site}/a#far"))]);
    assert!(s.view.scroll_position().1 > 1500.0);
    assert!(s.view.back());
    assert!(!s.view.is_loading());
    assert_eq!(s.view.scroll_position(), (0.0, 30.0));

    s.view.reload();
    s.finish();
    assert_eq!((s.view.title().as_str(), s.view.scroll_position()), ("A", (0.0, 30.0)));
    assert!(s.view.can_go_forward(), "reloading keeps what lies ahead");
}

#[test]
fn anchors_redirects_and_missing_pages() {
    let site = server();
    let s = setup();
    s.load(&format!("{site}/a#far"));
    assert!(s.view.scroll_position().1 > 1500.0, "the style sheet that moved it came later");
    s.load(&format!("{site}/moved#x"));
    assert_eq!(s.view.url(), Some(format!("{site}/b#x")));
    s.load(&format!("{site}/nothing"));
    assert_eq!(s.view.title(), "Missing");
}

#[test]
fn only_the_last_navigation_counts() {
    let site = server();
    let s = setup();
    s.view.navigate(&format!("{site}/slow"));
    s.load(&format!("{site}/b"));
    std::thread::sleep(Duration::from_millis(800));
    pump();
    assert_eq!(s.view.title(), "B");
    assert!(!s.events.borrow().contains(&Event::TitleChanged("Slow".into())));

    s.view.navigate(&format!("{site}/slow"));
    s.view.stop();
    assert!(!s.view.is_loading());
    std::thread::sleep(Duration::from_millis(800));
    pump();
    assert_eq!(s.view.title(), "B");
}

#[test]
fn failures_are_told_and_shown() {
    let s = setup();
    // A port that was free a moment ago.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    s.load(&format!("http://127.0.0.1:{port}/"));
    assert!(s.take().iter().any(|e| matches!(e, Event::Failed { .. })));
    s.view.select_all();
    assert!(s.view.selected_text().contains("could not be loaded"));
    assert!(!s.view.navigate("no address"));
}

#[test]
fn html_of_the_program_itself() {
    let s = setup();
    s.view.load_html("<title>One</title><style>body { margin: 0; font: 20px/20px Arial }</style><p style='margin: 0'>Some words here</p><p>More</p>", None);
    s.finish();
    // Dragging selects, and is no click.
    s.send(WM_LBUTTONDOWN, 1, 1, 10);
    s.send(WM_MOUSEMOVE, 1, 390, 10);
    s.send(WM_LBUTTONUP, 0, 390, 10);
    assert_eq!(s.view.selected_text(), "Some words here");
    s.click(200, 200);
    assert_eq!(s.view.selected_text(), "");
    s.send(WM_LBUTTONDBLCLK, 1, 5, 10);
    assert_eq!(s.view.selected_text(), "Some");
    s.view.load_html("<title>Two</title>", None);
    s.finish();
    assert!(s.view.back());
    s.finish();
    assert_eq!(s.view.title(), "One");
}

#[test]
fn links_that_are_not_followed() {
    let s = setup();
    s.view.load_html(
        "<style>body { margin: 0 } a { display: block; height: 20px }</style><a href='mailto:x@y.test'>1</a>
         <a href='javascript:alert(1)'>2</a><a href='data:text/html,x'>3</a><a href='file:///C:/Windows/win.ini'>4</a><a href=https://site.test/ target=_blank>5</a>",
        Some("https://site.test/"),
    );
    s.finish();
    s.take();
    for y in [10, 30, 50, 70, 90] {
        s.click(5, y);
    }
    let events: Vec<_> = s.take().into_iter().filter(|e| !matches!(e, Event::LinkHovered(_))).collect();
    assert_eq!(events, [Event::ExternalLink("mailto:x@y.test".into()), Event::NewViewRequested("https://site.test/".into())]);
    assert!(!s.view.is_loading());
}

#[test]
fn wheel_keys_and_zoom() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let s = setup();
    s.view.load_html("<div style='height: 3000px'>x</div>", None);
    s.finish();
    let key = |key: VIRTUAL_KEY| s.send(WM_KEYDOWN, key.0 as usize, 0, 0);
    let y = || s.view.scroll_position().1;
    s.send(WM_MOUSEWHEEL, (-120i32 as u32 as usize) << 16 & 0xffff0000, 10, 10);
    assert_eq!(y(), 100.0);
    key(VK_END);
    let end = y();
    assert!(end > 2600.0);
    key(VK_UP);
    assert!(y() < end);
    key(VK_HOME);
    assert_eq!(y(), 0.0);
    s.view.scroll_to(0.0, end);
    s.view.set_zoom(2.0);
    assert_eq!(s.view.zoom(), 2.0);
    assert!(y() > 2000.0);
    s.view.set_zoom(f32::NAN);
    assert_eq!(s.view.zoom(), 2.0);
    // The bar at the right edge: a click at its bottom goes to the end.
    s.view.set_zoom(1.0);
    s.view.scroll_to(0.0, 0.0);
    s.click(BOUNDS.width * 96 / unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(s.view.hwnd()) } as i32 - 5, 200);
    assert!(y() > 1000.0);
}

#[test]
fn a_form_from_start_to_end() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let site = server();
    let s = setup();
    s.load(&format!("{site}/form"));
    let key = |key: VIRTUAL_KEY| s.send(WM_KEYDOWN, key.0 as usize, 0, 0);
    let letters = |text: &str| text.encode_utf16().for_each(|c| s.send(WM_CHAR, c as usize, 0, 0));
    letters("lost");
    s.click(10, 10);
    letters("hx😀");
    key(VK_LEFT);
    key(VK_BACK);
    letters("i ");
    assert!(s.view.insert_text("yo"));
    key(VK_TAB);
    letters("lost");
    key(VK_SPACE);
    s.finish();
    // What was sent, and that it was the first time.
    let done = "t=hi+yo%F0%9F%98%80 1";
    assert_eq!((s.view.title().as_str(), s.view.url()), (done, Some(format!("{site}/save"))));
    s.view.reload();
    s.finish();
    assert_eq!(s.view.title(), done, "a form is not sent again");
    assert!(s.view.back());
    s.finish();
    assert_eq!(s.view.title(), "Form");
    assert!(s.view.forward());
    s.finish();
    assert_eq!(s.view.title(), done);
}

#[test]
fn several_views_do_not_mix() {
    let site = server();
    let window = window();
    let views: Vec<DustView> = (0..4).map(|_| DustView::new(window, BOUNDS).unwrap()).collect();
    for (i, view) in views.iter().enumerate() {
        view.navigate(&format!("{site}/{}", if i % 2 == 0 { "a" } else { "b" }));
    }
    wait("all views", || views.iter().all(|v| !v.is_loading()));
    let titles: Vec<String> = views.iter().map(|v| v.title()).collect();
    assert_eq!(titles, ["A", "B", "A", "B"]);
    // One can go while others stay, even while it loads.
    let mut views = views;
    views[0].navigate(&format!("{site}/slow"));
    let gone = views.remove(0).hwnd();
    assert!(!unsafe { IsWindow(Some(gone)) }.as_bool());
    std::thread::sleep(Duration::from_millis(700));
    pump();
    assert_eq!(views[1].title(), "A");
}

#[test]
fn views_outlive_their_window() {
    let site = server();
    let s = setup();
    s.view.navigate(&format!("{site}/slow"));
    unsafe { DestroyWindow(s.window).unwrap() };
    assert!(s.view.hwnd().is_invalid());
    s.view.navigate(&format!("{site}/b"));
    s.view.set_bounds(BOUNDS);
    s.view.copy();
    std::thread::sleep(Duration::from_millis(700));
    pump();
}

#[test]
fn the_handler_may_use_the_view() {
    let window = window();
    let view = DustView::new(window, BOUNDS).unwrap();
    let titles = Rc::new(RefCell::new(Vec::new()));
    let log = titles.clone();
    view.on_event(move |view, event| {
        if let Event::TitleChanged(title) = event {
            if title == "1" {
                view.load_html("<title>2</title>", None);
            }
            if title == "2" {
                // Another handler takes over, from within this one.
                let log = log.clone();
                view.on_event(move |_, event| log.borrow_mut().push(format!("new {event:?}")));
            }
            log.borrow_mut().push(title);
        }
    });
    view.load_html("<title>1</title>", None);
    wait("both", || !view.is_loading());
    assert_eq!(titles.borrow()[..2], ["1", "2"]);
    assert!(titles.borrow().last().unwrap().contains("Finished"));
}

#[test]
fn snapshots() {
    let url = Url::parse("about:blank").unwrap();
    let html = "<style>body { margin: 0; background: #00f }</style><img src='data:image/bmp;base64,Qk06AAAAAAAAADYAAAAoAAAAAQAAAAEAAAABABgAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAD/AA==' style='width: 50px; height: 900px; display: block'>";
    let image = snapshot(Source::Html(html, &url), 100, None, 1.0).unwrap();
    assert_eq!((image.width, image.height), (100, 900));
    let at = |x: usize, y: usize| &image.pixels[(y * 100 + x) * 4..][..4];
    assert_eq!((at(10, 800), at(99, 800)), (&[0, 0, 255, 255][..], &[255, 0, 0, 255][..]));
}

/// Needs the internet: `cargo test -p dust-view -- --ignored`
#[test]
#[ignore]
fn real_forms() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let s = setup();
    let key = |key: VIRTUAL_KEY| s.send(WM_KEYDOWN, key.0 as usize, 0, 0);
    // The answer says what was sent.
    s.load("https://httpbin.org/forms/post");
    key(VK_TAB);
    s.view.insert_text("Dust & Söhne");
    key(VK_RETURN);
    s.finish();
    assert_eq!(s.view.url().as_deref(), Some("https://httpbin.org/post"));
    s.view.select_all();
    let text = s.view.selected_text();
    assert!(text.contains(r#""custname": "Dust & Söhne""#) && text.contains(r#""Origin": "https://httpbin.org""#), "{text}");

    // Leads right to the article, over a redirect.
    s.load("https://en.wikipedia.org/wiki/Special:Search");
    assert!(s.view.insert_text("Rust (programming language)"), "the field asks for the focus itself");
    key(VK_RETURN);
    s.finish();
    assert!(s.view.title().starts_with("Rust (programming language)"), "{}", s.view.title());
}

#[test]
fn scripts_in_a_window() {
    let (address, s) = (server(), setup());
    s.load(&format!("{address}/script"));
    let title = |end: &str| {
        let start = Instant::now();
        while !s.view.title().ends_with(end) {
            assert!(start.elapsed() < Duration::from_secs(5), "{:?} instead of {end:?}", s.view.title());
            pump();
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    title(" timer");
    assert!(s.take().contains(&Event::Console { level: "log".into(), text: "hello".into() }));
    s.click(10, 10);
    s.send(WM_LBUTTONDBLCLK, 1, 10, 10);
    s.send(WM_LBUTTONUP, 0, 10, 10);
    title(" click:1 click:2 dbl");
    s.click(10, 30);
    s.send(WM_KEYDOWN, 'A' as usize, 0, 0);
    s.send(WM_CHAR, 'a' as usize, 0, 0);
    title(":KeyA input:a");
    s.send(WM_KEYDOWN, 0x0d, 0, 0);
    title(" Enter:Enter");
    s.click(10, 70);
    title(" change data:42");
    s.click(10, 90);
    title(" /pushed");
    assert_eq!(s.view.url().unwrap(), format!("{address}/pushed"));
    assert!(s.view.back());
    title(" pop:null:/script");
    assert!(s.view.forward());
    title(" pop:{\"at\":1}:/pushed");
    assert!(!s.view.is_loading(), "none of that loads anything");
    s.take();
    s.click(10, 110);
    let opened: Vec<_> = s.take().into_iter().filter(|e| matches!(e, Event::NewViewRequested(_))).collect();
    assert_eq!(opened, [Event::NewViewRequested(format!("{address}/b"))], "only what someone clicked for");
    s.click(10, 130);
    wait("b", || s.view.title() == "B");
    s.finish();
    assert_eq!(s.view.url().unwrap(), format!("{address}/b"));
    // Links still work with scripts around, and coming back begins anew.
    s.view.back();
    title(" timer");
    s.click(10, 50);
    wait("b again", || s.view.title() == "B");
}
