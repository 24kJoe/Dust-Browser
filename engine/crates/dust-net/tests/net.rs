use std::io::{Read, Write};
use std::net::TcpListener;

use dust_net::*;

fn url(text: &str) -> Url {
    Url::parse(text).unwrap_or_else(|| panic!("{text}"))
}

#[test]
fn addresses() {
    for (text, clean) in [
        ("HTTP://Example.COM", "http://example.com/"),
        ("https://a.b:443/x/../y/./z?q=a b#f g", "https://a.b/y/z?q=a%20b#f%20g"),
        ("http://a.b:8080/%7Ex/é", "http://a.b:8080/%7Ex/%C3%A9"),
        ("http://user:pass@a.b/", "http://a.b/"),
        ("http:\\\\a.b\\c", "http://a.b/c"),
        ("  http://a.b/x\n y ", "http://a.b/x%20y"),
        ("http://münchen.de/", "http://xn--mnchen-3ya.de/"),
        ("http://[::1]:80/a", "http://[::1]/a"),
        ("file:///C:/a%20b/c.html", "file:///C:/a%20b/c.html"),
        ("about:blank", "about:blank"),
    ] {
        assert_eq!(url(text).to_string(), clean, "{text}");
    }
    for bad in ["", "a.html", "//a.b", "http://", "http://a b/", "http://a.b:99999/", "http://a.b:x/", "1a:b", "http://a%00b/"] {
        assert!(Url::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn relative_addresses() {
    let base = url("https://a.b/c/d/e?x=1#y");
    for (text, clean) in [
        ("f", "https://a.b/c/d/f"),
        ("./f/", "https://a.b/c/d/f/"),
        ("../f?z", "https://a.b/c/f?z"),
        ("../../../../f", "https://a.b/f"),
        ("..", "https://a.b/c/"),
        ("/f", "https://a.b/f"),
        ("//g.h/f", "https://g.h/f"),
        ("?z=2", "https://a.b/c/d/e?z=2"),
        ("#z", "https://a.b/c/d/e?x=1#z"),
        ("", "https://a.b/c/d/e?x=1"),
        ("http://g.h", "http://g.h/"),
        ("mailto:a@b", "mailto:a@b"),
        ("f?u=http://x/y:z", "https://a.b/c/d/f?u=http://x/y:z"),
    ] {
        assert_eq!(base.join(text).map(|u| u.to_string()).as_deref(), Some(clean), "{text}");
    }
    assert_eq!(url("file:///C:/a/b.html").join("c.css").unwrap().to_string(), "file:///C:/a/c.css");
    assert!(url("data:text/html,x").join("a.css").is_none());
}

#[test]
fn files() {
    let folder = std::env::temp_dir().join(format!("dust net #{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("a 100%.html");
    std::fs::write(&path, "hi").unwrap();
    let address = Url::from_path(&path).unwrap();
    assert_eq!(address.to_path().unwrap(), path);
    let response = fetch(&Request::new(address)).unwrap();
    assert_eq!((response.body.as_slice(), response.content_type.as_str()), (&b"hi"[..], "text/html"));
    assert!(matches!(fetch(&Request::new(Url::from_path(&folder.join("none")).unwrap())), Err(Error::File(_))));
    std::fs::remove_dir_all(&folder).unwrap();
    // Not a word to other computers.
    assert!(url("file://server/share/x").to_path().is_none());
    assert!(url("file:////server/share/x").to_path().is_none());
}

#[test]
fn what_pages_may_load() {
    let (web, file) = (url("https://a.b/"), url("file:///C:/a.html"));
    assert!(may_load(&web, &url("http://c.d/")) && may_load(&file, &file) && may_load(&web, &url("data:,x")));
    assert!(!may_load(&web, &file) && !may_load(&web, &url("javascript:alert(1)")) && !may_load(&url("data:text/html,x"), &file));
}

#[test]
fn data_addresses() {
    let load = |text: &str| fetch(&Request::new(url(text))).map(|r| (r.content_type, String::from_utf8_lossy(&r.body).into_owned()));
    assert_eq!(load("data:text/html,<b>a%20b</b>").unwrap(), ("text/html".into(), "<b>a b</b>".into()));
    assert_eq!(load("data:;base64,aGVsbG8=").unwrap(), ("text/plain".into(), "hello".into()));
    assert!(load("data:;base64,a*b").is_err());
    assert_eq!(load("mailto:a@b"), Err(Error::Unsupported("mailto".into())));
}

#[test]
fn encodings() {
    assert_eq!(decode_text("é".as_bytes(), ""), "é");
    assert_eq!(decode_text(b"\xe9\x80", ""), "é€");
    assert_eq!(decode_text(b"\xe3\xd1\xcd\xc8\xc7", "text/html; charset=windows-1256"), "مرحبا");
    assert_eq!(decode_text(b"<meta charset='Shift_JIS'>\x93\xfa\x96\x7b", "text/html"), "<meta charset='Shift_JIS'>日本");
    assert_eq!(decode_text(b"\xff\xfea\0b\0", "text/html; charset=utf-8"), "ab");
    assert_eq!(decode_text(b"\xef\xbb\xbfa", ""), "a");
    assert_eq!(decode_text(b"", "x; charset=big5"), "");
}

/// A server that gives each request the answer for its path.
fn server(answers: &'static [(&'static str, &'static str)]) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut part = [0; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut part) {
                    Ok(n) if n > 0 => request.extend_from_slice(&part[..n]),
                    _ => break,
                }
            }
            let request = String::from_utf8_lossy(&request).into_owned();
            let path = request.split(' ').nth(1).unwrap_or("");
            let answer = answers.iter().find(|(p, _)| *p == path).map_or("404 Not Found\r\n\r\nnothing", |(_, a)| a);
            let _ = stream.write_all(format!("HTTP/1.1 {}", answer.replacen("\r\n", "\r\nConnection: close\r\n", 1)).as_bytes());
        }
    });
    port
}

#[test]
fn http() {
    let port = server(&[
        ("/a?b=c", "200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\nhello"),
        ("/moved", "302 Found\r\nLocation: /x/../a?b=c\r\n\r\n"),
        ("/chunks", "200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"),
    ]);
    let get = |path: &str| fetch(&Request::new(url(&format!("http://127.0.0.1:{port}{path}")))).unwrap();
    let response = get("/a?b=c");
    assert_eq!((response.status, response.body.as_slice()), (200, &b"hello"[..]));
    assert_eq!(response.content_type, "text/html; charset=utf-8");
    let response = get("/moved#part");
    assert_eq!(response.url.to_string(), format!("http://127.0.0.1:{port}/a?b=c#part"));
    assert_eq!(get("/chunks").body, b"abcde");
    assert_eq!(get("/none").status, 404);
}

#[test]
fn failures() {
    // A port that was just given back; nobody listens there.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert!(matches!(fetch(&Request::new(url(&format!("http://127.0.0.1:{port}/")))), Err(Error::Network(_))));
    let request = Request::new(url("http://127.0.0.1:1/"));
    request.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(fetch(&request).unwrap_err(), Error::Cancelled);
}

#[test]
fn in_the_background() {
    let loader = Loader::new();
    let (send, receive) = std::sync::mpsc::channel();
    for i in 0..20 {
        let send = send.clone();
        loader.load(Request::new(url(&format!("data:,{i}"))), move |r| send.send(r.unwrap().body).unwrap());
    }
    drop((loader, send));
    assert_eq!(receive.iter().count(), 20);
}

#[test]
fn what_can_wait_leaves_room() {
    let loader = Loader::new();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let wait = std::sync::Arc::new(std::sync::Mutex::new(wait));
    let (send, receive) = std::sync::mpsc::channel();
    for _ in 0..50 {
        let (send, wait) = (send.clone(), wait.clone());
        loader.load(Request { can_wait: true, ..Request::new(url("data:,later")) }, move |_| {
            // Goes on when the test lets go of the other end.
            let _ = wait.lock().unwrap().recv();
            send.send("later").unwrap();
        });
    }
    loader.load(Request::new(url("data:,soon")), move |_| send.send("soon").unwrap());
    assert_eq!(receive.recv().unwrap(), "soon");
    drop((go, loader));
    assert_eq!(receive.iter().count(), 50);
}

/// A server that says what it was asked and how often, or sends on.
fn echo() -> u16 {
    let mut count = 0;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut request = Vec::new();
            let mut byte = [0];
            while !request.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n > 0) {
                request.push(byte[0]);
            }
            let mut text = String::from_utf8_lossy(&request).into_owned();
            let length = text.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|n| n.parse::<usize>().unwrap())).unwrap_or(0);
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            text.push_str(&String::from_utf8_lossy(&body));
            let path = text.split(' ').nth(1).unwrap_or("").to_string();
            let head = match path.as_str() {
                "/login" => "302 Found\r\nSet-Cookie: key=1; HttpOnly; Path=/\r\nSet-Cookie: seen=2; Path=/\r\nLocation: /in",
                "/keep" => "307 Temporary Redirect\r\nLocation: /in",
                "/loop" => "302 Found\r\nLocation: /loop",
                "/away" => "302 Found\r\nLocation: file:///C:/x",
                "/open" => "200 OK\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: x-a\r\nAccess-Control-Allow-Methods: PUT",
                "/lasting" => "200 OK\r\nCache-Control: max-age=600",
                "/tagged" if text.contains("If-None-Match: \"a\"") => "304 Not Modified\r\nETag: \"a\"",
                "/tagged" => "200 OK\r\nCache-Control: no-cache\r\nETag: \"a\"",
                "/never" => "200 OK\r\nCache-Control: no-store, max-age=600",
                "/varies" => "200 OK\r\nCache-Control: max-age=600\r\nVary: Accept-Language",
                _ => "200 OK\r\nX-One: two",
            };
            count += 1;
            let text = match path.as_str() {
                _ if head.starts_with("304") => String::new(),
                "/lasting" | "/tagged" | "/never" | "/varies" => format!("{text}count {count}\n"),
                _ => text,
            };
            let _ = write!(stream, "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
        }
    });
    port
}

#[test]
fn sending_and_cookies() {
    let port = echo();
    let at = |path: &str| url(&format!("http://127.0.0.1:{port}{path}"));
    let ask = |request: Request| fetch(&request).map(|r| (String::from_utf8(r.body).unwrap(), r.headers));
    let post = |path: &str| Request {
        method: "POST".into(),
        body: Some(b"a=b".to_vec()),
        headers: vec![("Content-Type".into(), "application/x-www-form-urlencoded".into()), ("X-Bad".into(), "a\r\nX-Smuggled: 1".into()), ("Cookie".into(), "no=1".into())],
        from: Some(at("/page#part")),
        visit: true,
        ..Request::new(at(path))
    };
    let (text, headers) = ask(post("/x")).unwrap();
    assert!(text.starts_with("POST /x ") && text.ends_with("\r\n\r\na=b"), "{text}");
    assert!(text.contains(&format!("Referer: http://127.0.0.1:{port}/page\r\n")) && text.contains(&format!("Origin: http://127.0.0.1:{port}\r\n")));
    assert!(!text.contains("Smuggled") && !text.contains("Cookie"), "{text}");
    assert!(headers.contains(&("x-one".into(), "two".into())));

    // Cookies that come with a redirect are there right after it, and the form is not sent twice.
    let (text, _) = ask(post("/login")).unwrap();
    assert!(text.starts_with("GET /in ") && text.contains("Cookie: key=1; seen=2\r\n") && !text.contains("a=b"), "{text}");
    assert_eq!(script_cookies(&at("/"), None), "seen=2");
    let (text, _) = ask(post("/keep")).unwrap();
    assert!(text.starts_with("POST /in ") && text.ends_with("a=b"));

    // Another site that sends a form here does so without the cookies; a link has them.
    let foreign = |request: Request| ask(Request { from: Some(url("https://evil.test/")), ..request }).unwrap().0;
    let text = foreign(post("/x"));
    assert!(!text.contains("Cookie") && text.contains("Origin: https://evil.test\r\n"), "{text}");
    assert!(foreign(Request { visit: true, ..Request::new(at("/x")) }).contains("Cookie: key=1"));
    assert!(!foreign(Request::new(at("/x"))).contains("Cookie"));

    assert!(matches!(ask(Request::new(at("/loop"))), Err(Error::Network(_))));
    assert!(matches!(ask(Request { visit: true, ..Request::new(at("/away")) }), Err(Error::Network(_))));
}

#[test]
fn scripts_and_other_sites() {
    let port = echo();
    let at = |path: &str| url(&format!("http://127.0.0.1:{port}{path}"));
    let ask = |path: &str, method: &str, header: &str, from: &str| {
        let headers = if header.is_empty() { Vec::new() } else { vec![(header.to_string(), "1".to_string())] };
        fetch(&Request { method: method.into(), headers, from: Some(url(from)), script: true, ..Request::new(at(path)) }).map(|r| r.status)
    };
    let (own, foreign) = (at("/").to_string(), "https://other.test/");
    assert_eq!(ask("/x", "PUT", "X-B", &own), Ok(200));
    assert_eq!(ask("/x", "GET", "", foreign), Err(Error::Forbidden));
    assert_eq!(ask("/open", "GET", "", foreign), Ok(200));
    assert_eq!(ask("/open", "PUT", "X-A", foreign), Ok(200));
    assert_eq!(ask("/open", "DELETE", "", foreign), Err(Error::Forbidden));
    assert_eq!(ask("/open", "GET", "X-B", foreign), Err(Error::Forbidden));
}

/// Needs the internet: `cargo test -p dust-net -- --ignored`
#[test]
#[ignore]
fn https() {
    let response = fetch(&Request::new(url("https://example.com/"))).unwrap();
    assert_eq!(response.status, 200);
    assert!(decode_text(&response.body, &response.content_type).contains("Example Domain"));
    // That server is often slow, which says nothing about how its certificate is judged.
    let bad = (0..4)
        .map(|_| fetch(&Request::new(url("https://expired.badssl.com/"))))
        .find(|r| !matches!(r, Err(Error::Network(why)) if why.contains("too long")));
    assert!(matches!(&bad, Some(Err(Error::Network(why))) if why.contains("not secure")), "{bad:?}");
}

#[test]
fn answers_are_used_again() {
    let port = echo();
    let at = |path: &str| url(&format!("http://127.0.0.1:{port}{path}"));
    let page = url("http://127.0.0.1/");
    let ask = |path: &str, change: &dyn Fn(&mut Request)| {
        let mut request = Request { from: Some(page.clone()), ..Request::new(at(path)) };
        change(&mut request);
        let response = fetch(&request).unwrap();
        (response.status, String::from_utf8(response.body).unwrap())
    };
    let count = |text: &(u16, String)| text.1.lines().find_map(|l| l.strip_prefix("count ")).unwrap().parse::<u32>().unwrap();
    let first = ask("/lasting", &|_| ());
    assert_eq!(ask("/lasting", &|_| ()), first);
    let next = ask("/lasting", &|r| r.fresh = true);
    assert!(count(&next) > count(&first));
    assert_eq!(ask("/lasting", &|_| ()), next, "the new one takes its place");
    let other = ask("/lasting", &|r| r.from = Some(url("https://other.test/")));
    assert!(count(&other) > count(&next), "each site has its own");
    ask("/lasting", &|r| r.method = "POST".into());
    assert!(count(&ask("/lasting", &|_| ())) > count(&other), "sending something makes it old");
    let part = ask("/lasting", &|r| r.headers.push(("Range".into(), "bytes=0-1".into())));
    assert!(part.1.contains("bytes=0-1"));

    // Still the same, as the server says when it is asked.
    let first = ask("/tagged", &|_| ());
    assert_eq!((first.0, ask("/tagged", &|_| ())), (200, first.clone()));
    assert!(count(&ask("/never", &|_| ())) < count(&ask("/never", &|_| ())));
    let german = |r: &mut Request| r.headers.push(("Accept-Language".into(), "de".into()));
    let (one, two) = (ask("/varies", &|_| ()), ask("/varies", &german));
    assert!(count(&two) > count(&one));
    assert_eq!(ask("/varies", &german), two);

    dust_net::clear_cache();
    assert!(count(&ask("/varies", &german)) > count(&two));
}

#[test]
fn files_to_keep() {
    let big = "x".repeat(700_000);
    let answers: &[(&'static str, String)] = &[
        ("/get?n=1", "200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nContent-Disposition: attachment; filename=\"../a.txt\"\r\n\r\nhello".into()),
        ("/big.zip", format!("200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\n\r\n{big}", big.len())),
        ("/half.zip", format!("200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\n\r\n{big}", big.len() + 9)),
        ("/page", "200 OK\r\nContent-Type: text/html\r\nCache-Control: max-age=99\r\n\r\n<p>".into()),
        ("/to", "302 Found\r\nLocation: /big.zip\r\n\r\n".into()),
    ];
    let answers: Vec<(&'static str, &'static str)> = answers.iter().map(|(p, a)| (*p, &*a.clone().leak())).collect();
    let port = server(answers.leak());
    let at = |path: &str| url(&format!("http://127.0.0.1:{port}{path}"));
    let ask = |path: &str, keep: Keep| match fetch(&Request { keep, ..Request::new(at(path)) }) {
        Err(Error::Download(file)) => file,
        other => panic!("{path}: {other:?}"),
    };
    let folder = std::env::temp_dir().join(format!("dust downloads {}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let save = |file: &Download, path: &std::path::Path| {
        let (send, receive) = std::sync::mpsc::channel();
        file.save(path, move |p| _ = send.send(p));
        receive.iter().last().unwrap()
    };
    let there = || {
        let mut all: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all.join(", ")
    };

    // Only who can do something with a file gets one.
    assert_eq!(fetch(&Request::new(at("/get?n=1"))).unwrap().body, b"hello");
    assert!(fetch(&Request { keep: Keep::Files, ..Request::new(at("/page")) }).is_ok());
    let file = ask("/get?n=1", Keep::Files);
    assert_eq!((file.name(), file.size(), file.content_type()), ("a.txt", Some(5), "text/plain"));
    let path = file.free_path(&folder);
    assert_eq!(save(&file, &path), Progress::Done(5));
    assert_eq!(std::fs::read(&path).unwrap(), b"hello");
    assert!(std::fs::read_to_string(folder.join("a.txt:Zone.Identifier")).unwrap().contains("ZoneId=3"));
    assert!(matches!(save(&file, &path), Progress::Failed(_)));
    assert_eq!(file.free_path(&folder), folder.join("a (1).txt"));

    let file = ask("/to", Keep::Files);
    assert_eq!((file.name(), file.url().path.as_str()), ("big.zip", "/big.zip"));
    assert_eq!(save(&file, &folder.join("big.zip")), Progress::Done(big.len() as u64));
    assert_eq!(std::fs::read(folder.join("big.zip")).unwrap(), big.as_bytes());

    // Nothing is left of what did not work out.
    let file = ask("/half.zip", Keep::Files);
    assert!(matches!(save(&file, &folder.join("half.zip")), Progress::Failed(_)));
    let file = ask("/big.zip", Keep::Files);
    file.cancel();
    assert_eq!(save(&file, &folder.join("none.zip")), Progress::Cancelled);
    assert_eq!(there(), "a.txt, big.zip");

    // What was asked for as a file is one, even from the cache.
    let file = ask("/page", Keep::Always("my page".into()));
    assert_eq!(file.name(), "my page.html");
    assert!(matches!(fetch(&Request { keep: Keep::Always("x".into()), ..Request::new(at("/none")) }), Err(Error::Network(_))));
    let Err(Error::Download(file)) = fetch(&Request { keep: Keep::Always("a.csv".into()), ..Request::new(url("data:text/csv,1%2C2")) }) else { panic!() };
    assert_eq!(save(&file, &folder.join(file.name())), Progress::Done(3));
    assert_eq!(std::fs::read(folder.join("a.csv")).unwrap(), b"1,2");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn sends_a_lot() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let body: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
    let size = body.len();
    let reader = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut all = Vec::new();
        let mut part = vec![0; 65536];
        let start = loop {
            let n = stream.read(&mut part).unwrap();
            all.extend_from_slice(&part[..n]);
            if let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
        };
        while all.len() < start + size {
            let n = stream.read(&mut part).unwrap();
            all.extend_from_slice(&part[..n]);
        }
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").unwrap();
        (String::from_utf8_lossy(&all[..start]).into_owned(), all[start..].to_vec())
    });
    let request = Request { method: "POST".into(), body: Some(body.clone()), ..Request::new(url(&format!("http://127.0.0.1:{port}/"))) };
    assert_eq!(fetch(&request).unwrap().body, b"ok");
    let (heads, got) = reader.join().unwrap();
    assert!(heads.contains("Content-Length: 5000000"), "{heads}");
    assert!(got == body);
}
