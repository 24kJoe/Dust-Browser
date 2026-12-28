//! Pages in pages, with a made-up network.

use dust_render::DirectWrite;

use super::*;

struct Test {
    page: Page,
    /// Beginnings of addresses, and what is there. What comes before a `|` are headers.
    web: Vec<(&'static str, String)>,
    asked: Vec<Request>,
    left: Vec<Ask>,
    log: Vec<String>,
}

fn open(html: &str, web: &[(&'static str, &str)]) -> Test {
    let html = format!("<!DOCTYPE html><style>* {{ margin: 0 }} iframe {{ display: block; border: 0 }}</style><body>{html}");
    let mut page = Page::with_scripts(&html, Url::parse("https://site.test/dir/").unwrap(), Rc::new(DirectWrite::new().unwrap()), (400.0, 300.0), 1.0);
    page.start_scripts(Surroundings::default());
    let mut test = Test { page, web: web.iter().map(|(a, h)| (*a, h.to_string())).collect(), asked: Vec::new(), left: Vec::new(), log: Vec::new() };
    test.run();
    test
}

impl Test {
    fn run(&mut self) {
        let mut quiet = 0;
        for _ in 0..400 {
            self.page.run_timers();
            self.left.extend(self.page.follow(true));
            self.log.extend(self.page.take_log().into_iter().map(|(_, t)| t));
            let all = self.page.take_wanted();
            quiet = if all.is_empty() && !self.page.is_stale() { quiet + 1 } else { 0 };
            for wanted in all {
                let request = wanted.request(&self.page.url);
                let name = request.url.to_string();
                let found = self.web.iter().find(|(a, _)| name.starts_with(a)).map(|(_, h)| h.clone());
                let (heads, body) = match &found {
                    Some(text) => text.split_once('|').unwrap_or(("", text)),
                    None => ("", ""),
                };
                let headers = heads.lines().filter_map(|l| l.split_once(": ")).map(|(n, v)| (n.to_string(), v.to_string())).collect();
                let response = Response { url: request.url.clone(), status: if found.is_some() { 200 } else { 404 }, content_type: "text/html".into(), headers, body: body.as_bytes().to_vec() };
                self.asked.push(request);
                self.page.receive(wanted.finish(Ok(response)));
            }
            self.page.update();
            self.page.finish_loading();
            if quiet > 12 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn eval(&mut self, code: &str) -> String {
        let id = self.page.id;
        self.eval_in(id, code)
    }

    fn eval_in(&mut self, id: u64, code: &str) -> String {
        let result = self.page.find_mut(id).unwrap().work(|vm| match vm.run_script(code, "test.js", 1) {
            Ok(v) => vm.to_text(&v).unwrap_or_else(|_| "no text".into()),
            Err(e) => format!("failed: {}", vm.error_text(&e)),
        });
        result.unwrap_or("no machine".into())
    }

    fn inside(&self, at: usize) -> &Page {
        let mut all: Vec<_> = self.page.pages().collect();
        all.sort_by_key(|(n, _)| self.page.order_of(*n));
        all[at].1
    }

    fn text(&self, at: usize) -> String {
        self.inside(at).list.texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" ")
    }
}

const INNER: (&str, &str) = ("https://site.test/dir/inner", "<!DOCTYPE html><style>* { margin: 0 }</style><p>Inside<script>var here = location.href</script>");

#[test]
fn loads_and_lays_out() {
    let mut t = open("<iframe src=inner width=200 height=100 onload='window.loads = (window.loads || 0) + 1'></iframe><script>var done = 0; onload = () => done = loads</script>", &[INNER]);
    assert_eq!(t.text(0), "Inside");
    assert_eq!(t.inside(0).window(), (200.0, 100.0));
    assert_eq!(t.eval("loads + ' ' + done"), "1 1");
    // The page inside comes first, with a request that says who wants it.
    assert_eq!(t.asked[0].from.as_ref().unwrap().to_string(), "https://site.test/dir/");
    let id = t.inside(0).id;
    assert_eq!(t.eval_in(id, "[here, innerWidth, innerHeight, parent !== window, top === parent, parent.parent === parent].join()"), "https://site.test/dir/inner,200,100,true,true,true");
    // Another address, another page; one that is taken out goes away.
    t.web.push(("https://site.test/dir/two", "<p>Second".into()));
    t.eval("document.querySelector('iframe').src = 'two'");
    t.run();
    assert_eq!(t.text(0), "Second");
    assert_eq!(t.eval("loads"), "2");
    t.eval("document.querySelector('iframe').width = 120");
    t.run();
    assert_eq!(t.inside(0).window().0, 120.0);
    t.eval("document.querySelector('iframe').remove()");
    t.run();
    assert_eq!(t.page.pages().count(), 0);
}

#[test]
fn pages_without_an_address() {
    let mut t = open("<iframe srcdoc='<p>From here<script>var a = location.href, b = origin, c = document.baseURI</script><a href=x>x</a>'></iframe><iframe></iframe>", &[]);
    assert_eq!(t.text(0), "From here x");
    let id = t.inside(0).id;
    assert_eq!(t.eval_in(id, "[a, b, c, document.querySelector('a').href].join()"), "about:srcdoc,https://site.test,https://site.test/dir/,https://site.test/dir/x");
    assert!(t.asked.is_empty());
    let mut t = open("<iframe id=f></iframe><script>const d = f.contentWindow.document; d.open(); d.write('<p>Writ'); d.write('ten<script>var n = 1 + 1; document.body.append(n)<\\/script>'); d.close();</script>", &[]);
    assert_eq!(t.text(0), "Written 2");
    // What is put together with the methods of the document counts as well.
    t.eval("const g = document.body.appendChild(document.createElement('iframe')); g.contentDocument.body.innerHTML = '<b>Bold</b>'; 0");
    t.run();
    assert_eq!(t.text(1), "Bold");
}

#[test]
fn never_ends_up_in_itself() {
    let t = open("<iframe src='/dir/#a'></iframe><iframe src=a></iframe>", &[("https://site.test/dir/a", "<p>A<iframe src=b></iframe>"), ("https://site.test/dir/b", "<p>B<iframe src=a></iframe>")]);
    assert_eq!(t.asked.len(), 2, "{:?}", t.asked.iter().map(|r| r.url.to_string()).collect::<Vec<_>>());
}

#[test]
fn messages() {
    let inner = "<script>
        onmessage = (e) => {
            if (e.data.port) { e.data.port.onmessage = (m) => e.data.port.postMessage(m.data * 2); return; }
            e.source.postMessage({ got: e.data, from: e.origin, same: e.source === parent }, e.origin);
        };
        parent.postMessage('ready', '*');
        parent.postMessage('not for you', 'https://elsewhere.test');
    </script>";
    let html = "<iframe src='https://other.test/x' name=box></iframe><script>
        const seen = [], f = document.querySelector('iframe');
        onmessage = (e) => { seen.push(e.data); if (e.data === 'ready') {
            from = e.origin; right = e.source === f.contentWindow && frames[0] === e.source && window.box === e.source && length === 1;
            const o = { list: [1, , 'x'], when: new Date(5), map: new Map([[1, new Set([2])]]), bytes: new Uint8Array([1, 200]), none: undefined, big: 10n, not: NaN }; o.self = o;
            e.source.postMessage(o, 'https://other.test');
            const c = new MessageChannel(); c.port1.onmessage = (m) => { doubled = m.data; };
            e.source.postMessage({ port: c.port2 }, '*', [c.port2]); c.port1.postMessage(21);
        } };
    </script>";
    let mut t = open(html, &[("https://other.test/x", inner)]);
    let code = "const g = seen[1].got; [seen.length, from, right, seen[1].from, seen[1].same, g.self === g, 1 in g.list, g.list.length, g.when.getTime(), g.map.get(1).has(2), g.bytes[1], 'none' in g, g.big, g.not, doubled].join()";
    assert_eq!(t.eval(code), "2,https://other.test,true,https://site.test,true,true,false,3,5,true,200,true,10,NaN,42", "{:?}", t.log);
    // Strangers can't look into each other.
    let look = "let r = []; for (const f of [() => frames[0].document, () => frames[0].x, () => frames[0].location.href]) try { f(); r.push('no') } catch (e) { r.push(e.name) } r.join() + document.querySelector('iframe').contentDocument";
    assert_eq!(t.eval(look), "SecurityError,SecurityError,SecurityErrornull");
}

#[test]
fn sandboxes_and_strangers() {
    let inner = "<script>let s; try { localStorage.a = 1; s = 'kept' } catch (e) { s = e.name } document.cookie = 'a=1; Secure; SameSite=None'; document.body.append(origin + ' [' + document.cookie + ']'); fetch('https://site.test/dir/data')</script>";
    let t = open("<iframe src=inner sandbox></iframe><iframe src=inner sandbox=allow-scripts></iframe><iframe src='data:text/html,<script>document.write(origin)</script>'></iframe>", &[("https://site.test/dir/inner", inner)]);
    assert_eq!(t.text(0), "");
    assert_eq!(t.text(1), "null []");
    let request = t.asked.iter().find(|r| r.url.path == "/dir/data").unwrap();
    assert_eq!(request.from.as_ref().unwrap().scheme, "about");
    assert_eq!(request.within.as_ref().unwrap().host, "site.test");
}

#[test]
fn some_sites_do_not_want_it() {
    let around = [Url::parse("https://a.site.test/x").unwrap()];
    let ask = |headers: &[(&str, &str)]| {
        let headers = headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        is_refused(&Response { url: Url::parse("https://other.test/").unwrap(), status: 200, content_type: String::new(), headers, body: Vec::new() }, &around)
    };
    assert!(!ask(&[]));
    assert!(ask(&[("x-frame-options", "SAMEORIGIN")]) && ask(&[("x-frame-options", "deny")]) && !ask(&[("x-frame-options", "allowall")]));
    let policy = |p: &str| ask(&[("content-security-policy", p), ("x-frame-options", "DENY")]);
    assert!(policy("frame-ancestors 'none'") && policy("default-src *; frame-ancestors 'self'") && policy("frame-ancestors https://site.test"));
    assert!(!policy("frame-ancestors *") && !policy("frame-ancestors 'self' https://*.site.test") && !policy("Frame-Ancestors https:") && !policy("frame-ancestors a.site.test:443"));
    assert!(policy("frame-ancestors *, frame-ancestors 'none'") && policy("frame-ancestors *.site.test:8443"));
    let t = open("<iframe src='https://other.test/'></iframe><script>1</script>", &[("https://other.test/", "x-frame-options: DENY|<p>Secret")]);
    assert!(!t.text(0).contains("Secret") && t.log[0].contains("other.test"), "{:?}", t.log);
}

#[test]
fn links_and_forms_lead_somewhere() {
    let inner = "<a id=a href=two>a</a><a id=b href=/up target=_top>b</a><a id=c href=/new target=_blank>c</a><script>const go = (n) => document.getElementById(n).click()</script>";
    let mut t = open("<iframe name=box src=inner></iframe><a href=three target=box>x</a><script>1</script>", &[("https://site.test/dir/inner", inner), ("https://site.test/dir/two", "<p>Two<script>1</script>"), ("https://site.test/dir/three", "<p>Three<script>1</script>")]);
    let id = t.inside(0).id;
    t.eval_in(id, "go('b'); go('c'); 0");
    t.run();
    assert!(matches!(&t.left[..], [Ask::Away { visit: a, .. }, Ask::Away { visit: b, .. }] if a.url.path == "/up" && !a.own && b.url.path == "/new" && b.own), "{:?}", t.left);
    t.left.clear();
    t.eval_in(id, "go('a'); 0");
    t.run();
    assert_eq!(t.text(0), "Two");
    let link = t.page.doc.descendants(dust_html::Document::ROOT).find(|&n| t.page.doc.name(n) == "a").unwrap();
    let action = t.page.activate(link);
    t.page.ask(Ask::Act(action, false));
    t.run();
    assert_eq!(t.text(0), "Three");
    // Each window has a history of its own.
    let id = t.inside(0).id;
    assert_eq!(t.eval_in(id, "history.length"), "3");
    t.eval_in(id, "history.back(); 0");
    t.run();
    assert_eq!(t.text(0), "Two");
    t.eval("frames.box.location = 'inner'; 0");
    t.run();
    assert_eq!(t.text(0), "a b c");
    assert!(t.left.is_empty(), "{:?}", t.left);
}

#[test]
fn the_outermost_page_is_not_for_everyone() {
    let mut t = open("<iframe src='https://other.test/x'></iframe>", &[("https://other.test/x", "<script>const go = () => { top.location = 'https://bad.test/' }</script>")]);
    let id = t.inside(0).id;
    t.eval_in(id, "go(); 0");
    assert!(t.page.follow(false).is_empty());
    t.eval_in(id, "go(); 0");
    assert_eq!(t.page.follow(true).len(), 1);
    let t2 = open("<iframe sandbox='allow-scripts' src='https://other.test/x'></iframe>", &[("https://other.test/x", "<script>top.location = 'https://bad.test/'; open('https://bad.test/')</script>")]);
    assert!(t2.left.is_empty(), "{:?}", t2.left);
}

#[test]
fn mouse_keys_and_scrolling() {
    let inner = "<!DOCTYPE html><style>* { margin: 0 } button, input { display: block; border: 0; padding: 0; height: 20px; width: 100px } div { height: 500px }</style><button onclick='hits.push(event.clientX + \" \" + event.clientY)'>b</button><input id=i><div></div><script>var hits = []; onmousemove = () => hits.push('m')</script>";
    let mut t = open("<input id=first><div style='height: 30px'></div><iframe src=inner width=200 height=100 style='margin-left: 50px'></iframe><input id=last><script>var hits = []; onmousemove = (e) => hits.push(e.target.tagName)</script>", &[("https://site.test/dir/inner", inner)]);
    let id = t.inside(0).id;
    let opening = t.page.list.openings[0].rect;
    let at = (opening.x + 10.0, opening.y + 5.0);
    assert_eq!(t.page.under(at), (id, (10.0, 5.0)));
    assert_eq!(t.page.place_out(id, Rect::new(10.0, 5.0, 1.0, 1.0)).unwrap().x, at.0);
    let (own, m) = (t.page.id, Mouse { at, ..Mouse::default() });
    t.page.tell_crossing(own, id, &m);
    let inner = Mouse { at: (10.0, 5.0), count: 1, ..m };
    let page = t.page.find_mut(id).unwrap();
    page.tell_mouse("move", &inner);
    page.tell_mouse("down", &inner);
    page.tell_mouse("up", &inner);
    page.tell_click(&inner, false);
    assert_eq!(t.eval_in(id, "hits.join()"), "m,10 5");
    assert_eq!(t.eval("hits.join()"), "IFRAME");
    // The wheel moves the page inside until it can't go on.
    assert!(t.page.scroll_at(at, (0.0, 1000.0)));
    assert_eq!(t.page.find(id).unwrap().scroll().1, 440.0);
    assert!(t.page.is_stale());
    assert!(!t.page.scroll_at(at, (0.0, 1000.0)));
    // Tab goes in at one end and out at the other.
    let mut places = Vec::new();
    for back in [false, false, false, false, false, true, true] {
        t.page.tab(back);
        let page = t.page.find(t.page.active()).unwrap();
        places.push(format!("{}{}", if page.id == id { "in " } else { "" }, page.focused().map_or("none".into(), |n| page.doc.attr(n, "id").unwrap_or(page.doc.name(n)).to_string())));
    }
    assert_eq!(places, ["first", "in button", "in i", "last", "first", "last", "in i"]);
    assert_eq!(t.eval("document.activeElement.tagName"), "IFRAME");
    t.page.find_mut(id).unwrap().edit_with(Some("hey"), "insertText", |p| p.insert("hey"));
    assert_eq!(t.eval_in(id, "i.value"), "hey");
}

#[test]
fn far_ones_can_wait() {
    let mut t = open("<iframe src=inner loading=lazy></iframe><div style='height: 3000px'></div><iframe src=inner?2 loading=lazy></iframe>", &[INNER]);
    assert_eq!(t.asked.len(), 1);
    t.page.scroll_to((0.0, 2500.0));
    t.run();
    assert_eq!(t.asked.len(), 2);
}

#[test]
fn drawn_in_their_place() {
    let t = open("<body style='background: #00f'><iframe src=inner width=100 height=50 style='margin: 20px 0 0 30px; border-radius: 10px'></iframe>", &[("https://site.test/dir/inner", "<!DOCTYPE html><style>* { margin: 0 }</style><div style='position: fixed; left: 10px; top: 10px; width: 20px; height: 20px; background: #f00'></div><div style='margin-left: 50px; height: 500px; width: 90px; background: #0f0'></div><iframe style='position: absolute; left: 40px; top: 0; width: 10px; height: 10px; border: 0' srcdoc='<body style=\"background: #fff\">'></iframe>")]);
    let mut surface = dust_render::Surface::in_memory(Rc::new(DirectWrite::new().unwrap()), (400, 300), 1.0).unwrap();
    t.page.show(&Look::default(), &mut |frame| surface.draw(frame).unwrap());
    let image = surface.pixels().unwrap();
    let at = |x: usize, y: usize| { let p = &image.pixels[(y * 400 + x) * 4..]; (p[2], p[1], p[0]) };
    // Through a page without a background, the one below is seen.
    assert_eq!([at(5, 5), at(35, 45), at(45, 35), at(75, 25), at(85, 40), at(140, 40), at(90, 100)], [(0, 0, 255), (0, 0, 255), (255, 0, 0), (255, 255, 255), (0, 255, 0), (0, 0, 255), (0, 0, 255)]);
    // A round corner.
    assert_ne!(at(31, 21), (0, 255, 0));
}

#[test]
fn files_from_inside() {
    let inner = "<a id=a href='data:,x' download=x>a</a><input type=file id=i><script>1</script>";
    let web = [("https://site.test/dir/inner", inner), ("https://site.test/dir/file", "content-disposition: attachment|x")];
    let mut t = open("<iframe src=inner></iframe><iframe src=inner sandbox='allow-scripts'></iframe><iframe src=file></iframe>", &web);
    for (at, wanted) in [(0, 2), (1, 1)] {
        let id = t.inside(at).id;
        t.eval_in(id, "a.click(); i.click()");
        let asks = t.page.follow(true);
        assert_eq!(asks.len(), wanted, "{asks:?}");
        assert!(matches!(asks.last(), Some(Ask::Files(page, _)) if *page == id));
    }
    let keeps: Vec<bool> = t.asked.iter().map(|r| r.keep == dust_net::Keep::Files).collect();
    assert_eq!(keeps, [true, false, true]);
}
