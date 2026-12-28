use dust_layout::FixedMeasure;

use super::super::{Loaded, Stale};
use super::*;

/// A page in a window of 200 by 100, in letters 5 wide and 10 high, with its scripts begun.
fn start(html: &str) -> Page {
    let html = format!("<!DOCTYPE html><style>* {{ margin: 0 }} body {{ font: 10px/10px x }}</style><body>{html}");
    let mut page = Page::with_scripts(&html, Url::parse("https://site.test/dir/page?q=1").unwrap(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    page.start_scripts(Surroundings { history: 1, ..Surroundings::default() });
    page.update();
    page
}

/// The same once everything is loaded.
fn page(html: &str) -> Page {
    let mut page = start(html);
    page.finish_loading();
    go_on(&mut page, 0);
    page
}

/// Lets scripts go on that want to within some time.
fn go_on(page: &mut Page, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms + 3);
    while let Some(at) = page.wake_at().filter(|&at| at <= end) {
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
        page.run_timers();
        page.update();
    }
}

/// Everything that scripts wrote since the last time.
fn log(page: &mut Page) -> String {
    page.take_log().into_iter().map(|(level, text)| if level == "log" { text } else { format!("{level}: {text}") }).collect::<Vec<_>>().join("|")
}

/// What an expression is, as text.
fn eval(page: &mut Page, code: &str) -> String {
    let result = page.work(|vm| match vm.run_script(code, "test.js", 1) {
        Ok(v) => vm.to_text(&v).unwrap_or_else(|_| "no text".into()),
        Err(e) => format!("failed: {}", vm.error_text(&e)),
    });
    result.unwrap_or("no scripts".into())
}

#[track_caller]
fn all(page: &mut Page, list: &[(&str, &str)]) {
    for (code, wanted) in list {
        assert_eq!(eval(page, code), *wanted, "{code}");
    }
}

fn script(page: &mut Page, wanted: &Wanted, text: Option<&str>) {
    let Wanted::Script(number, url) = wanted else { panic!("{wanted:?} is no script") };
    page.receive(Loaded::Script(*number, text.map(|t| (url.clone(), t.into()))));
}

fn at(x: f32, y: f32) -> Mouse {
    Mouse { at: (x, y), count: 1, ..Mouse::default() }
}

fn click(page: &mut Page, x: f32, y: f32) {
    page.tell_mouse("down", &at(x, y));
    page.press((x, y), false);
    page.tell_focus();
    page.tell_mouse("up", &at(x, y));
    page.tell_click(&at(x, y), false);
    page.tell_focus();
}

const EMPTY: &str = "<script>0</script>";

#[test]
fn pages_without_scripts_have_no_machine() {
    assert!(!page("<p>text <a href=x>link</a>").is_live());
    assert!(page("<p onclick='x()'>text").is_live());
    assert!(page("<a href='javascript:x()'>text</a>").is_live());
}

#[test]
fn scripts_change_what_is_shown() {
    let mut p = page("<div id=a>old</div><script>document.getElementById('a').textContent = 'new text'; document.title = 'T'</script>");
    assert_eq!(p.title(), "T");
    let shown: String = p.list.texts.iter().map(|t| t.text.as_str()).collect();
    assert!(shown.contains("new"), "{shown}");
    eval(&mut p, "a.style.width = '30px'; a.style.height = '7px'; a.className = 'x y'; const s = document.createElement('style'); s.textContent = '.y { margin-left: 4px }'; document.head.append(s)");
    all(&mut p, &[
        ("const r = a.getBoundingClientRect(); [r.x, r.y, r.width, r.height].join()", "4,0,30,7"),
        ("a.offsetWidth + ' ' + a.offsetLeft", "30 4"),
        ("getComputedStyle(a).marginLeft + getComputedStyle(a).width + getComputedStyle(a).display", "4px30pxblock"),
        ("s.sheet.cssRules.length + s.sheet.cssRules[0].selectorText", "1.y"),
        ("s.sheet.insertRule('.x { height: 9px !important }', 0); a.offsetHeight", "9"),
        ("s.remove(); a.offsetHeight", "7"),
        ("a.outerHTML", "<div id=\"a\" style=\"width: 30px; height: 7px;\" class=\"x y\">new text</div>"),
    ]);
}

#[test]
fn the_tree() {
    let mut p = page("<ul id=u><li class='a b'>1<li class=a>2<li>3</ul><template id=t><b>in</b></template><script>0</script>");
    all(&mut p, &[
        ("u.children.length + u.firstElementChild.textContent + u.lastChild.nodeName", "31LI"),
        ("[...document.querySelectorAll('li.a')].map(e => e.innerText).join()", "1,2"),
        ("u.querySelector(':scope > li:nth-child(2)').textContent", "2"),
        ("try { document.querySelector('[') } catch (e) { e.name }", "SyntaxError"),
        ("u.insertAdjacentHTML('beforeend', '<li>4<i>x</i>'); u.lastChild.innerHTML", "4<i>x</i>"),
        ("u.prepend('t', document.createElement('hr')); u.childNodes.length", "6"),
        ("u.firstChild.nodeType + u.childNodes[1].tagName", "3HR"),
        ("t.content.firstChild.outerHTML + t.childNodes.length", "<b>in</b>0"),
        ("document.importNode(t.content, true).childNodes.length", "1"),
        ("const c = u.cloneNode(true); c.isConnected + ' ' + c.children.length + (c === u)", "false 5false"),
        ("u.contains(u.lastChild) + ' ' + (u.compareDocumentPosition(t) & 4)", "true 4"),
        ("u.closest('body') === document.body", "true"),
        ("u.dataset.someThing = 5; u.getAttribute('data-some-thing')", "5"),
        ("u.classList.toggle('on'); u.classList.add('z'); u.className", "on z"),
        ("try { u.firstElementChild.append(u) } catch (e) { e.name }", "HierarchyRequestError"),
        ("u.nonsense = {}; u.nonsense === document.getElementById('u').nonsense", "true"),
        ("u instanceof HTMLUListElement && u instanceof Node && !(u instanceof HTMLDivElement)", "true"),
        ("new DOMParser().parseFromString('<p>a<p>b', 'text/html').body.children.length", "2"),
        ("u.innerHTML = '<script>console.log(1)</' + 'script>'; u.firstChild.tagName", "SCRIPT"),
    ]);
    assert_eq!(log(&mut p), "", "what innerHTML makes does not run");
}

#[test]
fn order_of_scripts() {
    let mut p = start(
        "<script src=a.js></script><script>console.log('inline', document.readyState)</script><script src=d.js defer></script>
         <script src=free.js async></script><script type=module>console.log('module')</script><script type=text/x>console.log('no')</script><script nomodule>console.log('no')</script>
         <script>document.addEventListener('DOMContentLoaded', () => console.log('content')); onload = () => console.log('load', document.readyState)</script>",
    );
    let wanted = p.take_wanted();
    assert_eq!(wanted.iter().map(|w| w.url().path.clone()).collect::<Vec<_>>(), ["/dir/a.js", "/dir/d.js", "/dir/free.js"]);
    assert_eq!(log(&mut p), "", "the first holds up the others");
    script(&mut p, &wanted[1], Some("console.log('defer', document.readyState)"));
    script(&mut p, &wanted[2], Some("console.log('free')"));
    assert_eq!(log(&mut p), "free");
    script(&mut p, &wanted[0], Some("console.log('a', document.currentScript.src)"));
    assert_eq!(log(&mut p), "a https://site.test/dir/a.js|inline loading|defer interactive|module|content");
    p.finish_loading();
    p.finish_loading();
    assert_eq!(log(&mut p), "load complete");
}

#[test]
fn styles_hold_up_scripts() {
    let mut p = start("<link rel=stylesheet href=a.css onload='console.log(\"sheet\")'><p id=x>x</p><script>console.log(x.offsetHeight)</script>");
    assert_eq!(log(&mut p), "");
    let wanted = p.take_wanted();
    let Wanted::Sheet(index, url) = &wanted[0] else { panic!() };
    p.receive(Loaded::sheet(*index, Some((url.clone(), "#x { height: 33px }".into()))));
    go_on(&mut p, 0);
    assert_eq!(log(&mut p), "33|sheet");
}

#[test]
fn modules() {
    let mut p = start(
        "<script type=importmap>{\"imports\": {\"lib\": \"/lib/main.js\", \"deep/\": \"/deep/\"}}</script>
         <script type=module>import x, { y } from 'lib'; import 'deep/z.js'; console.log(x, y, import.meta.url)</script><script defer src=late.js></script>
         <script type=module>import('./gone.js').catch(e => console.log(e.name))</script>",
    );
    let wanted = p.take_wanted();
    let mut names: Vec<_> = wanted.iter().map(|w| w.url().path.clone()).collect();
    names.sort();
    assert_eq!(names, ["/deep/z.js", "/dir/late.js", "/lib/main.js"]);
    let give = |p: &mut Page, list: &[Wanted], end: &str, text: Result<&str, &str>| {
        let Some(Wanted::Module(name, _)) = list.iter().find(|w| w.url().path.ends_with(end)) else { panic!("{end}") };
        p.receive(Loaded::Module(name.clone(), text.map(String::from).map_err(String::from)));
    };
    script(&mut p, wanted.iter().find(|w| matches!(w, Wanted::Script(..))).unwrap(), Some("console.log('late')"));
    give(&mut p, &wanted, "z.js", Ok("console.log('z')"));
    assert_eq!(log(&mut p), "");
    give(&mut p, &wanted, "main.js", Ok("export default 1; export const y = 2"));
    assert_eq!(log(&mut p), "z|1 2 https://site.test/dir/page?q=1|late");
    let more = p.take_wanted();
    give(&mut p, &more, "gone.js", Err("not there"));
    assert_eq!(log(&mut p), "TypeError");
}

#[test]
fn document_write_and_added_scripts() {
    let mut p = start(
        "<p>1</p><script>document.write('<p id=w>2</p><script>console.log(\"inner\", !!document.getElementById(\"w\"))</' + 'script>'); console.log('outer')</script><p>3</p>
         <script>const s = document.createElement('script'); s.textContent = 'console.log(\"added\")'; document.body.append(s); console.log('after');
         const t = document.createElement('script'); t.src = 'x.js'; t.onload = () => console.log('t loaded'); t.onerror = () => console.log('t failed'); document.body.append(t)</script>",
    );
    assert_eq!(log(&mut p), "outer|inner true|added|after");
    assert_eq!(eval(&mut p, "[...document.querySelectorAll('p')].map(e => e.textContent).join('')"), "123");
    let wanted = p.take_wanted();
    script(&mut p, &wanted[0], None);
    assert_eq!(log(&mut p), "t failed");
}

#[test]
fn timers_and_promises() {
    let mut p = page(
        "<script>setTimeout(() => console.log('t20'), 20); setTimeout(() => { console.log('t0'); Promise.resolve().then(() => console.log('then')) }); setTimeout(() => console.log('t0b'));
         const stop = setTimeout(() => console.log('no')); clearTimeout(stop); requestAnimationFrame(() => console.log('frame'));
         let n = 0; const i = setInterval(() => { if (++n === 3) { clearInterval(i); console.log('three') } }, 1); Promise.resolve().then(() => console.log('first')); queueMicrotask(() => console.log('second'))</script>",
    );
    go_on(&mut p, 60);
    let said = log(&mut p);
    assert!(said.starts_with("first|second|t0|then|t0b"), "{said}");
    for part in ["t20", "frame", "three"] {
        assert!(said.contains(part), "{said}");
    }
    assert!(!said.contains("no"));
    assert!(p.wake_at().is_none(), "nothing is left to do");
}

#[test]
fn events_and_clicks() {
    let mut p = page(
        "<div id=o onclick='console.log(\"attr\", event.target.id)'><button id=b style='display: block; width: 50px; height: 20px'>x</button></div><a id=l href='/next' style='display: block; height: 20px'>link</a>
         <script>o.addEventListener('click', e => console.log('capture', e.eventPhase), true); b.addEventListener('click', e => console.log('b', e.clientX, e.isTrusted), { once: true });
         document.onmousedown = e => console.log('down', e.button); l.onclick = e => { console.log('l'); if (window.stop1) e.preventDefault() }</script>",
    );
    click(&mut p, 10.0, 10.0);
    assert_eq!(log(&mut p), "down 0|capture 1|b 10 true|attr b");
    eval(&mut p, "b.click()");
    assert_eq!(log(&mut p), "capture 1|attr b");
    assert!(p.take_asks().is_empty());
    click(&mut p, 10.0, 30.0);
    let asks = p.take_asks();
    assert!(matches!(&asks[..], [Ask::Act(Action::Go(v), false)] if v.url.to_string() == "https://site.test/next"), "{asks:?}");
    eval(&mut p, "window.stop1 = true");
    click(&mut p, 10.0, 30.0);
    assert!(p.take_asks().is_empty());
}

#[test]
fn fields_and_forms() {
    let mut p = page(
        "<form id=f action=/go><input id=i name=t value=ab style='display: block; width: 100px; height: 20px'><input type=checkbox id=c name=c><select id=s name=s><option>1<option value=two>2</select><button id=b>ok</button></form>
         <script>for (const n of ['input', 'change', 'focus', 'blur', 'submit', 'keydown']) f.addEventListener(n, e => { console.log(n, e.target.id, e.data ?? e.key ?? ''); if (n === 'submit' && !window.sends) e.preventDefault() }, true)</script>",
    );
    click(&mut p, 95.0, 5.0);
    let key = Key { name: "x".into(), code: "KeyX".into(), number: 88, ..Key::default() };
    assert!(!p.tell_key("keydown", &key));
    assert!(p.edit_with(Some("x"), "insertText", |p| p.insert("x")));
    assert_eq!(eval(&mut p, "i.value + i.selectionStart + (document.activeElement === i)"), "abx3true");
    assert_eq!(log(&mut p), "focus i |keydown i x|input i x");
    let action = p.enter();
    assert_eq!(action, Action::Nothing);
    assert_eq!(log(&mut p), "change i |submit f ");
    assert!(p.take_asks().is_empty());
    all(&mut p, &[
        ("i.value = 'set'; i.value + i.getAttribute('value')", "setab"),
        ("c.click(); c.checked", "true"),
        ("s.value = 'two'; s.selectedIndex + s.options.length", "3"),
        ("[...new FormData(f)].join('&')", "t,set&c,on&s,two"),
        ("f.elements.t === i && f.t === i && f.elements.length", "4"),
        ("i.required = true; i.value = ''; f.checkValidity()", "false"),
        ("i.value = 'v'; window.sends = true; f.requestSubmit(); 1", "1"),
    ]);
    let asks = p.take_asks();
    assert!(matches!(&asks[..], [Ask::Act(Action::Go(v), false)] if v.url.to_string() == "https://site.test/go?t=v&c=on&s=two"), "{asks:?}");
}

#[test]
fn requests() {
    let mut p = page(
        "<script>fetch('/data?x=1', { method: 'POST', body: JSON.stringify({ a: 1 }), headers: { 'X-One': '1', Cookie: 'no' } }).then(async r => console.log(r.status, r.ok, r.headers.get('x-two'), (await r.json()).b));
         const x = new XMLHttpRequest(); x.open('GET', 'other'); x.onload = () => console.log('xhr', x.responseText, x.readyState); x.send();
         fetch('file:///C:/secret').catch(e => console.log(e.name)); const a = new AbortController(); fetch('/slow', { signal: a.signal }).catch(e => console.log(e.name)); a.abort()</script>",
    );
    let answers: Vec<_> = p.take_wanted().into_iter().filter_map(|w| if let Wanted::Answer(n, r) = w { Some((n, *r)) } else { None }).collect();
    let post = &answers.iter().find(|a| a.1.url.path == "/data").unwrap();
    assert_eq!((post.1.method.as_str(), post.1.body.as_deref(), post.1.script), ("POST", Some(&b"{\"a\":1}"[..]), true));
    assert!(post.1.headers.iter().any(|h| h.0.eq_ignore_ascii_case("x-one")) && !post.1.headers.iter().any(|h| h.0.eq_ignore_ascii_case("cookie")));
    let answer = |r: &dust_net::Request, body: &str| Response { url: r.url.clone(), status: 200, content_type: "application/json".into(), headers: vec![("x-two".into(), "2".into())], body: body.into() };
    p.receive(Loaded::Answer(post.0, Ok(answer(&post.1, "{\"b\": \"héy\"}"))));
    let other = answers.iter().find(|a| a.1.url.path == "/dir/other").unwrap();
    p.receive(Loaded::Answer(other.0, Ok(answer(&other.1, "text"))));
    go_on(&mut p, 5);
    let said = log(&mut p);
    for part in ["200 true 2 héy", "xhr text 4", "TypeError", "AbortError"] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(answers.iter().all(|a| a.1.url.scheme != "file"));
}

#[test]
fn addresses_and_history() {
    let mut p = page("<script>onpopstate = e => console.log('pop', JSON.stringify(e.state)); onhashchange = e => console.log('hash', e.newURL)</script>");
    all(&mut p, &[
        ("location.pathname + location.search + location.host", "/dir/page?q=1site.test"),
        ("new URL('../x?a=1&b=2#h', location).searchParams.get('b')", "2"),
        ("const u = new URL('http://a.test:81/p'); u.port = ''; u.hash = 'z'; u.searchParams.append('k', 'ä b'); u.href", "http://a.test/p?k=%C3%A4+b#z"),
        ("history.pushState({ n: 1 }, '', '/new?x'); location.href + history.state.n", "https://site.test/new?x1"),
        ("try { history.pushState(null, '', 'https://other.test/') } catch (e) { e.name }", "SecurityError"),
        ("location.hash = 'part'; location.assign('https://other.test/'); history.back(); 1", "1"),
    ]);
    let asks = p.take_asks();
    assert_eq!(asks.len(), 4, "{asks:?}");
    assert!(matches!(&asks[0], Ask::Push { url, state, replace: false } if url.path == "/new" && &**state == "{\"n\":1}"));
    assert!(matches!(&asks[1], Ask::Go { url, replace: false } if url.fragment.as_deref() == Some("part")));
    assert_eq!(asks[3], Ask::Travel(-1));
    p.moved_to(Url::parse("https://site.test/dir/page?q=1#x").unwrap(), Some("{\"n\":0}"), true);
    assert_eq!(log(&mut p), "pop {\"n\":0}|hash https://site.test/dir/page?q=1#x");
}

#[test]
fn keeping_things() {
    let mut p = page("<script>document.cookie = 'seen=1; path=/'; localStorage.a = 1; sessionStorage.setItem('b', 2)</script>");
    all(&mut p, &[
        ("document.cookie.includes('seen=1')", "true"),
        ("localStorage.getItem('a') + sessionStorage.b + localStorage.getItem('b') + localStorage.length", "12null1"),
        ("try { localStorage.big = 'x'.repeat(6e6) } catch (e) { e.name }", "QuotaExceededError"),
        ("localStorage.clear(); localStorage.length", "0"),
    ]);
}

#[test]
fn observers() {
    let mut p = page(
        "<div id=a style='height: 20px'></div><div style='height: 300px'></div><div id=z>z</div>
         <script>new MutationObserver(l => console.log('mutations', l.length, l[0].type)).observe(a, { childList: true, attributes: true });
         new ResizeObserver(l => console.log('size', l[0].contentRect.height)).observe(a); new IntersectionObserver(l => console.log('seen', l[0].isIntersecting)).observe(z); onscroll = () => console.log('scroll', scrollY)</script>",
    );
    go_on(&mut p, 40);
    let said = log(&mut p);
    assert!(said.contains("size 20") && said.contains("seen false"), "{said}");
    eval(&mut p, "a.append('x'); a.title = 't'; a.style.height = '30px'; scrollTo(0, 1000)");
    p.update();
    go_on(&mut p, 40);
    let said = log(&mut p);
    for part in ["mutations 3 childList", "size 30", "seen true", "scroll"] {
        assert!(said.contains(part), "{part} in {said}");
    }
}

#[test]
fn custom_elements() {
    let mut p = page(
        "<my-box a=1>x</my-box><script>customElements.define('my-box', class extends HTMLElement { static observedAttributes = ['a']; constructor() { super(); console.log('new') }
         connectedCallback() { console.log('in', this.textContent) } disconnectedCallback() { console.log('out') } attributeChangedCallback(n, o, v) { console.log(n, o, v) } })</script>",
    );
    assert_eq!(log(&mut p), "new|a null 1|in x");
    eval(&mut p, "const e = document.querySelector('my-box'); e.setAttribute('a', 2); e.remove(); document.body.innerHTML = '<my-box>y</my-box>'");
    assert_eq!(log(&mut p), "a 1 2|out|new|in y");
}

#[test]
fn errors_are_told_and_do_no_harm() {
    let mut p = page("<script>window.onerror = (m, f, l) => console.log(m, l)</script><script>\nundefinedThing()</script><script>syntax error</script><script>console.log('goes on')</script><script>Promise.reject(new Error('lost'))</script>");
    let said = log(&mut p);
    assert!(said.contains("undefinedThing is not defined 2") && said.contains("goes on") && said.contains("lost"), "{said}");
}

#[test]
fn runaway_scripts_are_stopped() {
    let mut p = page("<p id=x>x</p><script>x.textContent = 'before'; (() => { const eat = []; while (true) eat.push(new Array(1000).fill(eat.length)) })()</script><script>console.log('still here')</script>");
    let said = log(&mut p);
    assert!(said.contains("error: ") && said.contains("still here"), "{said}");
    assert!(p.is_live());
    for _ in 0..2 {
        eval(&mut p, "while (true) document.body.append('x'.repeat(1e6))");
    }
    assert!(!p.is_live(), "after three times the page has to do without");
    assert!(log(&mut p).contains("turned off"));
    p.update();
    p.finish_loading();
    assert!(p.wake_at().is_none() && p.stale == Stale::Nothing);
    assert_eq!(p.doc.text_content(p.doc.by_id("x").unwrap()), "before");
}

#[test]
fn endless_pages_are_cut_off() {
    let mut p = page("<p id=x>x</p><script>for (let i = 0; i < 20; i++) document.body.append('word '.repeat(2e4))</script>");
    assert!(log(&mut p).contains("too large"));
    let length: usize = eval(&mut p, "document.body.textContent.length").parse().unwrap();
    assert!((900_000..1 << 20).contains(&length), "{length}");
    let mut p = Page::new(&"<b>a</b>".repeat(100_000), Url::parse("https://site.test/").unwrap(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    p.update();
    assert!(p.doc.descendants(Document::ROOT).count() < 40_000);
}

#[test]
fn elements_with_their_own_tree() {
    let mut p = page("<style>x-a:not(:defined) { width: 1px } x-a { width: 50px; display: block }</style><x-a id=e>seen</x-a><script></script>");
    assert_eq!(eval(&mut p, "getComputedStyle(e).width"), "1px");
    let result = eval(&mut p, "customElements.define('x-a', class extends HTMLElement {
        connectedCallback() { this.attachShadow({ mode: 'open' }).innerHTML = '<b class=q>hid</b><slot></slot>' }
    });
    const r = e.shadowRoot, b = r.querySelector('.q'); let twice; try { e.attachShadow({ mode: 'open' }) } catch (x) { twice = x.name }
    [getComputedStyle(e).width, r.host === e, r instanceof ShadowRoot, b.getRootNode() === r, b.getRootNode({ composed: true }) === document, twice, e.textContent, document.querySelector('.q'), r.innerHTML].join()");
    assert_eq!(result, "50px,true,true,true,true,NotSupportedError,seen,,<b class=\"q\">hid</b><slot></slot>");
}

#[test]
fn what_is_for_those_without_scripts() {
    let mut p = page("<style>* { display: block }</style><noscript id=n><p>none</p></noscript><script></script>");
    assert_eq!(eval(&mut p, "n.offsetHeight + n.textContent + new URL('a/../b?c#d', 'x:/e/f').href"), "0<p>none</p>x:/e/b?c#d");
    let mut p = Page::make(dust_html::parse("<noscript><p id=x>shown</p></noscript>"), Url::parse("https://site.test/").unwrap(), &Url::parse("https://site.test/").unwrap(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    p.update();
    assert!(p.doc.descendants(Document::ROOT).any(|n| p.doc.name(n) == "p"));
}

#[test]
fn own_properties_stay_apart() {
    let mut p = page("<div id=d style='--w-size:1px;--w:2px;margin-top:3px'></div><script></script>");
    assert_eq!(eval(&mut p, "d.style.setProperty('--w', '4px'); d.style.margin = '5px'; d.style.cssText"), "--w-size: 1px; --w: 4px; margin: 5px;");
}

#[test]
fn templates_made_by_scripts() {
    let mut p = page("<script></script>");
    assert_eq!(eval(&mut p, "const t = document.createElement('template'); t.innerHTML = '<tr><td>a</td></tr>'; t.content.childNodes.length + t.innerHTML + t.childNodes.length"), "1<tr><td>a</td></tr>0");
}

#[test]
fn removed_nodes_are_let_go() {
    let mut p = page(&format!("<input id=i>{EMPTY}"));
    let field = p.doc.by_id("i").unwrap();
    p.focus(Some(field), false);
    assert!(p.is_editing());
    eval(&mut p, "i.remove()");
    p.update();
    assert!(!p.is_editing() && p.focused().is_none());
}

#[test]
fn places_of_what_is_moved() {
    let mut p = page(
        "<style>div { width: 40px; height: 10px; position: absolute; left: 0; top: 0 }</style><div id=a style='transform: translate(30px, 5px)'></div>
         <div id=b style='left: 100px; top: 100px; transform: rotate(90deg)'><div id=c style='width: 10px'></div></div><div id=d style='scale: 2; transform-origin: 0 0'></div><script></script>",
    );
    let mut at = |id: &str| eval(&mut p, &format!("(r => [r.x, r.y, r.width, r.height].map(Math.round).join())({id}.getBoundingClientRect())"));
    assert_eq!([at("a"), at("b"), at("c"), at("d")], ["30,5,40,10", "115,85,10,40", "115,85,10,10", "0,0,80,20"]);
    assert_eq!(eval(&mut p, "getComputedStyle(a).transform + getComputedStyle(b).transform"), "matrix(1, 0, 0, 1, 30, 5)matrix(0, 1, -1, 0, 0, 0)");
}

#[test]
fn container_queries() {
    let mut p = page(
        "<style>body { margin: 0 } .c { container-type: inline-size } #a { width: 300px } #b { width: 500px; container-name: big }
           p { height: 10px; margin: 0; color: rgb(1, 1, 1); transition: height 9s }
           @container (width >= 400px) { p { height: 20px } } @container big (min-width: 10px) { p { color: rgb(2, 2, 2) } }
           @container (height > 0px) { p { height: 99px } } @container nobody (width > 0px) { p { height: 98px } } @container { p { height: 97px } }
           @container (width < 350px) { .n { width: 450px } .n p { margin-left: 5px } }
         </style>
         <div class=c id=a><p id=x></p><div class='c n'><p id=w></p></div></div><div class=c id=b><p id=y></p></div><script></script>",
    );
    let mut height = |id: &str| eval(&mut p, &format!("{id}.offsetHeight + getComputedStyle({id}).color"));
    assert_eq!([height("x"), height("y"), height("w")], ["10rgb(1, 1, 1)", "20rgb(2, 2, 2)", "20rgb(1, 1, 1)"]);
    // When it grows, so does what depends on it.
    assert_eq!(eval(&mut p, "a.style.width = '600px'; x.offsetHeight + getComputedStyle(a).containerType"), "20inline-size");
}

#[test]
fn containers_in_containers() {
    let mut p = page(
        "<style>#o { display: flex; width: 400px } #c { flex: 1 1 0px; container-type: inline-size } #s { width: 0 }
           @container (width > 300px) { i { color: red } } #o:has(#c) #s { width: 10px }
           #c { container-type: inline-size } @container (width > 300px) { #q { container-type: size; height: 1px } } @container (height > 0px) { #q b { height: 5px } }</style>
         <div id=o><div id=c><i>a</i><div id=q><div><b></b></div></div></div><div id=s></div></div><script></script>",
    );
    assert_eq!(eval(&mut p, "c.offsetWidth"), "390");
}

#[test]
fn streams_that_are_asked_for_more() {
    let mut p = page("<script>let n = 0; const s = new ReadableStream({ pull(c) { n < 3 ? c.enqueue(n++) : c.close(); } }); (async () => { const r = s.getReader(); let t = ''; for (let p; !(p = await r.read()).done; ) t += p.value; console.log(t); })()</script>");
    assert_eq!(log(&mut p), "012");
}

#[test]
fn shadow_trees_are_shown() {
    // From the HTML, with styles that stay where they are.
    let mut p = page("<style>* { margin: 0 } p { height: 10px } x-a { display: block; width: 300px } x-a::part(top) { width: 70px } .in { width: 1px !important }</style>
        <x-a id=a class=dark><template shadowrootmode=open><style>
            :host { width: 200px; height: 90px } :host(.dark) { color: rgb(1, 2, 3) } :host(.light) { color: red } :host-context(body) b { width: 33px }
            p { height: 20px } ::slotted(p) { padding-top: 5px; height: 50px } ::slotted(.no) { padding-top: 50px } .in, b { display: block; width: 60px }
            :host > .in { height: 7px } :host(.dark) .in i { display: block; height: 3px }
        </style><div class=in part=top><i></i></div><p></p><b></b><slot></slot></template><p id=given>x</p></x-a><p id=out>y</p><script></script>");
    let result = eval(&mut p, "const r = a.shadowRoot, at = (e, n) => getComputedStyle(e)[n], q = (s) => r.querySelector(s);
        [at(a, 'width'), at(a, 'height'), at(a, 'color'), at(q('b'), 'width'), at(q('p'), 'height'), at(given, 'height'), at(given, 'paddingTop'), at(out, 'height'), at(out, 'paddingTop'),
         at(q('.in'), 'width'), at(q('.in'), 'height'), at(q('i'), 'height'), given.assignedSlot === q('slot'), given.getBoundingClientRect().top].join()");
    assert_eq!(result, "300px,90px,rgb(1, 2, 3),33px,20px,10px,5px,10px,0px,70px,7px,3px,true,47");
    // A class outside changes things inside.
    assert_eq!(eval(&mut p, "a.className = 'light'; [at(a, 'color'), at(q('i'), 'height') !== '3px'].join()"), "rgb(255, 0, 0),true");
}

#[test]
fn shadow_trees_from_scripts() {
    let mut p = page("<div id=h><b id=one>1</b><b id=two slot=s>2</b></div><script></script>");
    assert_eq!(eval(&mut p, "const r = h.attachShadow({ mode: 'open' }), log = [];
        r.innerHTML = '<slot id=x></slot><slot id=y name=s><u>own</u></slot>';
        const x = r.getElementById('x'), y = r.getElementById('y');
        r.addEventListener('slotchange', (e) => log.push(e.target.id));
        [x.assignedNodes().length, y.assignedElements()[0] === two, document.getElementById('x'), h.offsetHeight > 0, r.host === h, h.shadowRoot === r].join()"), "1,true,,true,true,true");
    assert_eq!(eval(&mut p, "log.join()"), "x,y");
    eval(&mut p, "log.length = 0; two.slot = ''");
    assert_eq!(eval(&mut p, "[log.join(), x.assignedElements().length, y.assignedNodes().length, y.assignedNodes({ flatten: true })[0].localName].join()"), "x,y,2,0,u");
    // Sheets that are made once and used in many trees.
    assert_eq!(eval(&mut p, "const s = new CSSStyleSheet(); s.replaceSync('u { display: block; width: 44px }'); r.adoptedStyleSheets.push(s);
        const u = r.querySelector('u'), w = () => getComputedStyle(u).width, a1 = w(); s.replaceSync('u { display: block; width: 45px }'); const a2 = w();
        s.insertRule('u { height: 9px }', 1); const a3 = getComputedStyle(u).height; r.adoptedStyleSheets = []; [a1, a2, a3, w(), r.adoptedStyleSheets.length].join()"), "44px,45px,9px,auto,0");
    let error = eval(&mut p, "let e1, e2; try { r.append(h) } catch (e) { e1 = e.name } try { one.attachShadow({ mode: 'open' }) } catch (e) { e2 = e.name } [e1, e2].join()");
    assert_eq!(error, "HierarchyRequestError,NotSupportedError");
    assert_eq!(eval(&mut p, "const d = document.createElement('div'); d.setHTMLUnsafe('<p><template shadowrootmode=closed>z</template></p>'); const n = d.innerHTML; d.innerHTML = '<p><template shadowrootmode=open>z</template></p>'; [n, d.firstChild.shadowRoot, d.firstChild.childNodes.length].join()"), "<p></p>,,1");
}

#[test]
fn events_leave_shadow_trees() {
    let mut p = page("<div id=o><div id=h><b id=l>light</b></div></div><script></script>");
    let result = eval(&mut p, "const r = h.attachShadow({ mode: 'open' }), log = []; r.innerHTML = '<p><slot></slot><input></p>';
        const i = r.querySelector('input'), names = new Map([[window, 'w'], [document, 'd'], [document.documentElement, 'html'], [document.body, 'body'], [r, 'root']]), name = (n) => n && (names.get(n) || n.id || n.localName);
        for (const t of [i, r, h, o, document]) t.addEventListener('x', (e) => log.push(name(t) + ':' + name(e.target) + e.eventPhase));
        const all = []; const go = (from, how) => { log.length = 0; let way; h.onx = null; const e = new Event('x', how); o.addEventListener('x', () => way = e.composedPath().map(name).join('>'), { once: true }); from.dispatchEvent(e); all.push(log.join(' ') + ' ' + way + ' ' + name(e.target)); };
        go(i, { bubbles: true, composed: true }); go(i, { bubbles: true }); go(i, { composed: true }); go(l, { bubbles: true });
        all.join('\\n')");
    assert_eq!(result.replace("\\n", "\n"), "input:input2 root:input3 h:h2 o:h3 d:h3 input>p>root>h>o>body>html>d>w h
input:input2 root:input3 undefined h
input:input2 h:h2 undefined h
root:l3 h:l3 o:l3 d:l3 l>slot>p>root>h>o>body>html>d>w l");
    // The focus, seen from outside and from inside.
    let result = eval(&mut p, "log.length = 0; for (const t of [r, o]) t.addEventListener('focusin', (e) => log.push(name(t) + ':' + name(e.target)));
        i.focus(); [log.join(' '), name(document.activeElement), name(r.activeElement), l.closest('div').id, i.closest('#h')].join()");
    assert_eq!(result, "root:input o:h,h,input,h,");
    // Moving within one is nothing that those outside have to know.
    let result = eval(&mut p, "log.length = 0; for (const t of [r, o]) t.addEventListener('mouseover', (e) => log.push(name(t) + ':' + name(e.target) + '<' + name(e.relatedTarget)));
        i.dispatchEvent(new MouseEvent('mouseover', { bubbles: true, composed: true, relatedTarget: r.querySelector('p') })); i.dispatchEvent(new MouseEvent('mouseover', { bubbles: true, composed: true, relatedTarget: o })); log.join(' ')");
    assert_eq!(result, "root:input<p root:input<o o:h<o");
}

#[test]
fn elements_in_shadow_trees_come_to_life() {
    let mut p = page("<x-out id=e>in</x-out><script></script>");
    let result = eval(&mut p, "const log = [];
        customElements.define('x-in', class extends HTMLElement { connectedCallback() { log.push('in+') } disconnectedCallback() { log.push('in-') } });
        customElements.define('x-out', class extends HTMLElement { constructor() { super(); this.attachShadow({ mode: 'closed' }).innerHTML = '<x-in></x-in><slot></slot>' } connectedCallback() { log.push('out+') } });
        const n = document.createElement('x-out'); log.push('|'); document.body.append(n); n.remove(); [log.join(' '), e.shadowRoot, e.innerText].join()");
    assert_eq!(result, "in+ out+ | out+ in+ in-,,in");
}

#[test]
fn items_with_a_rank() {
    // An item with a `z-index` is above what comes later, without being positioned.
    let mut p = page("<div style='display: flex'><b id=x style='z-index: 1; width: 50px; height: 50px'></b><b id=y style='position: relative; left: -50px; width: 50px; height: 50px'></b></div><script></script>");
    assert_eq!(eval(&mut p, "const first = () => document.elementFromPoint(10, 10).id, a = first(); x.style.zIndex = 'auto'; [a, first(), getComputedStyle(x).position].join()"), "x,y,static");
}

#[test]
fn the_mouse_in_shadow_trees() {
    let mut p = page("<style>* { margin: 0 } x-a { display: block } x-a:hover { width: 77px } svg { width: auto }</style><x-a id=h><b id=l style='display: block; height: 20px'>light</b></x-a><script></script>");
    eval(&mut p, "const log = []; h.attachShadow({ mode: 'open' }).innerHTML = '<style>a { display: block } a:hover { height: 40px }</style><a href=\"/there\"><slot></slot></a>';
        const a = h.shadowRoot.querySelector('a'); for (const n of [h, a, l]) for (const t of ['mouseenter', 'mouseleave']) n.addEventListener(t, (e) => log.push((n.id || 'a') + t.slice(5, 6)))");
    p.update();
    assert_eq!(p.link_at((5.0, 5.0)).unwrap().0.path, "/there");
    p.hover(Some((5.0, 5.0)));
    assert_eq!(eval(&mut p, "[getComputedStyle(h).width, getComputedStyle(a).height, document.elementFromPoint(5, 35).id, h.shadowRoot.elementFromPoint(5, 35) === a].join()"), "77px,40px,h,true");
}

#[test]
fn elements_that_are_fields() {
    let mut p = page("<style>x-f { display: block; width: 10px } x-f:state(bad) { width: 20px }</style><form id=f><x-f id=e name=n></x-f><input name=i value=1></form><script></script>");
    let result = eval(&mut p, "const log = []; let own;
        customElements.define('x-f', class extends HTMLElement { static formAssociated = true; constructor() { super(); own = this.attachInternals() } formAssociatedCallback(f) { log.push(f.id) } formResetCallback() { log.push('reset') } });
        const w = () => getComputedStyle(e).width, sent = () => new URLSearchParams(new FormData(f)).toString();
        own.setFormValue('v'); const a = [own.validity.valid, own.form === f, w(), sent(), f.elements.length];
        own.setValidity({ valueMissing: true }, 'Say something'); own.states.add('bad'); const b = [own.validity.valueMissing, own.validationMessage, f.checkValidity(), w()];
        const d = new FormData(); d.append('x', '1'); d.append('y', '2'); own.setFormValue(d); own.setValidity({}); own.states.delete('bad'); f.reset();
        [a, b, sent(), f.checkValidity(), w(), e.matches(':state(bad)'), log].join()");
    assert_eq!(result, "true,true,10px,n=v&i=1,2,true,Say something,false,20px,x=1&y=2&i=1,true,10px,false,f,reset");
}

#[test]
fn images_as_wide_as_they_are() {
    // This used to go around in circles until there was no room left.
    let mut p = page("<section style='display: flex'><img id=x width=512 height=323 style='width: max-content; max-height: 80px'></section><script></script>");
    assert_eq!(eval(&mut p, "x.offsetWidth >= 0"), "true");
}

#[test]
fn copies_come_to_life_before_they_are_in_the_page() {
    // What is printed was compared with Chrome.
    let mut p = page(
        "<template id=t><x-a><x-b></x-b></x-a></template><div id=h></div><script>
        const L = [], show = t => console.log(t + ': ' + L.splice(0).join(', '));
        const make = n => customElements.define(n, class extends HTMLElement {
            constructor() { super(); L.push('new ' + n + (this.hasOwnProperty('v') ? ' own' : '')); }
            connectedCallback() { L.push('in ' + n); }
            set v(x) { L.push('set ' + n); }
        });
        make('x-a'); make('x-b');
        let f = document.importNode(t.content, true); f.querySelector('x-b').v = 1; show('import');
        h.appendChild(f); show('added');
        f = t.content.cloneNode(true); f.querySelector('x-b').v = 1; show('asleep');
        h.appendChild(f); show('added');
        const d = document.createElement('div'); d.innerHTML = '<x-a></x-a>'; d.firstChild.v = 1; show('html');
        h.firstElementChild.cloneNode(true).v = 1; show('copy');
        const q = document.createElement('template'); q.innerHTML = '<x-a></x-a>'; q.content.firstChild.v = 1; show('template');
        new DOMParser().parseFromString('<x-a></x-a>', 'text/html'); show('elsewhere');
        document.createRange().createContextualFragment('<x-a></x-a>'); show('range');
        </script>",
    );
    assert_eq!(
        log(&mut p).split('|').collect::<Vec<_>>(),
        [
            "import: new x-a, new x-b, set x-b",
            "added: in x-a, in x-b",
            "asleep: ",
            "added: new x-a, in x-a, new x-b own, in x-b",
            "html: new x-a, set x-a",
            "copy: new x-a, new x-b, set x-a",
            "template: ",
            "elsewhere: ",
            "range: new x-a",
        ]
    );
}

#[test]
fn custom_elements_hear_of_changes_in_order() {
    // Chrome prints the same.
    let code = r#"const L=[];const show=t=>console.log(t+': '+L.splice(0).join(', '));
const mk=(n,f={})=>customElements.define(n,class extends HTMLElement{static get observedAttributes(){return['a']}constructor(){super();L.push('new '+n)}connectedCallback(){L.push('in '+n);f.in&&f.in(this)}disconnectedCallback(){L.push('out '+n)}attributeChangedCallback(k,o,v){L.push(n+' a='+v)}});
mk('p-move',{in(e){const c=e.firstElementChild;if(c){const w=document.createElement('div');w.append(c);e.append(w)}}});
mk('p-drop',{in(e){e.innerHTML=''}});mk('p-attr',{in(e){e.firstElementChild.setAttribute('a',1)}});mk('k-id');
const h=document.createElement('div');document.body.append(h);
const make=(p,k)=>{const e=document.createElement(p),c=document.createElement(k);e.append(c);return e};
let e=make('p-move','k-id');show('made');h.append(e);show('move');h.append(e);show('again');e.remove();show('gone');
h.append(make('p-drop','k-id'));show('drop');h.append(make('p-attr','k-id'));show('attr');
for(const p of['p-move','p-drop','p-attr']){const t=document.createElement('template');t.innerHTML='<'+p+'><k-id a=0></k-id></'+p+'>';h.append(t.content);show('asleep '+p)}
h.innerHTML='<l-ate><k-id></k-id></l-ate>';show('html');mk('l-ate',{in(e){e.append(e.firstChild)}});show('late');
h.replaceChildren();show('empty');"#;
    assert_eq!(
        log(&mut page(&format!("<script>{code}</script>"))).split('|').collect::<Vec<_>>(),
        [
            "made: new p-move, new k-id",
            "move: in p-move, in k-id, out k-id, in k-id",
            "again: out p-move, in p-move, out k-id, in k-id, out k-id, in k-id",
            "gone: out p-move, out k-id",
            "drop: new p-drop, new k-id, in p-drop, in k-id, out k-id",
            "attr: new p-attr, new k-id, in p-attr, in k-id, k-id a=1",
            "asleep p-move: new p-move, in p-move, new k-id, k-id a=0, in k-id",
            "asleep p-drop: new p-drop, in p-drop, new k-id, k-id a=0",
            "asleep p-attr: new p-attr, in p-attr, new k-id, k-id a=1, in k-id",
            "html: new k-id, in k-id, out p-drop, out p-attr, out k-id, out p-move, out k-id, out p-drop, out p-attr, out k-id",
            "late: new l-ate, in l-ate, out k-id, in k-id",
            "empty: out l-ate, out k-id",
        ]
    );
}

#[test]
fn popovers() {
    let mut p = page(
        "<button id=b popovertarget=p>b</button><div id=p popover style='margin:0; inset:auto; left:50px; top:50px'>x</div><div id=m popover=manual>y</div><script>
        const L = [], shown = e => e.matches(':popover-open') + ' ' + getComputedStyle(e).display;
        for (const t of ['beforetoggle', 'toggle']) p.addEventListener(t, e => L.push(t + ' ' + e.oldState + ' ' + e.newState));
        </script>",
    );
    all(&mut p, &[
        ("shown(p) + ', ' + shown(m)", "false none, false none"),
        ("[p.popover, m.popover, b.popover].join()", "auto,manual,"),
        ("p.showPopover(); m.showPopover(); shown(p) + ', ' + shown(m)", "true block, true block"),
        ("b.click(); shown(p)", "false none"),
        ("b.click(); shown(p)", "true block"),
        ("try { b.showPopover() } catch (e) { e.name }", "NotSupportedError"),
    ]);
    // Clicking elsewhere closes those that close by themselves.
    p.tell_mouse("down", &at(150.0, 90.0));
    all(&mut p, &[("shown(p) + ', ' + shown(m)", "false none, true block"), ("m.hidePopover(); shown(m)", "false none")]);
    go_on(&mut p, 0);
    all(&mut p, &[("L.filter(t => t.startsWith('b')).join()", "beforetoggle closed open,beforetoggle open closed,beforetoggle closed open,beforetoggle open closed"), ("L.length", "8")]);
}

#[test]
fn scripts_take_turns_with_other_things() {
    let html = "<head><script>console.log(1)</script></head><body><script>console.log(2)</script><script defer src='a.js'></script><script>console.log(3)</script>";
    let mut p = Page::with_scripts(html, Url::parse("https://site.test/").unwrap(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    p.start_scripts(Surroundings { slice: Some(Duration::ZERO), ..Surroundings::default() });
    assert_eq!((log(&mut p), p.is_paused(), p.is_waiting_for_scripts()), ("1".into(), true, false));
    p.run_timers();
    assert_eq!((log(&mut p), p.is_paused()), ("2".into(), true));
    p.run_timers();
    assert_eq!((log(&mut p), p.is_paused()), ("3".into(), false));
    let wanted = p.take_wanted();
    script(&mut p, &wanted[0], Some("console.log(4)"));
    assert_eq!((log(&mut p), p.is_paused()), ("4".into(), false));
    let slow = Page::with_scripts("<head><script src='b.js'></script></head>", p.url.clone(), Rc::new(FixedMeasure), (200.0, 100.0), 1.0);
    let mut slow = slow;
    slow.start_scripts(Surroundings::default());
    assert!(slow.is_waiting_for_scripts());
}
