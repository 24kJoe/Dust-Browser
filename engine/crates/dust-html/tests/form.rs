use dust_html::*;

fn id(doc: &Document, id: &str) -> NodeId {
    doc.by_id(id).unwrap_or_else(|| panic!("no {id}"))
}

fn sent(doc: &Document, by: Option<&str>) -> String {
    doc.submission(id(doc, "f"), by.map(|b| id(doc, b))).query()
}

#[test]
fn sends_what_counts() {
    let doc = parse(
        "<form id=f action=/go><input name=a value='x y&z'><input name=b type=checkbox checked><input name=c type=checkbox>
         <input name=d type=radio value=1><input name=d type=radio value=2 checked><input name=e disabled value=no><input value=noname>
         <fieldset disabled><input name=no value=no></fieldset><input type=hidden name=h value=ü><textarea name=t>\nl1\nl2</textarea>
         <select name=s><option>one<option value=2 selected>two</select><select name=s2><option disabled>no<option> first  one </select>
         <select name=m multiple><option selected>p<option>q<option selected>r</select>
         <button name=go value=1 id=go>x</button><input type=submit name=go2 id=go2 value=2 formaction=/other formmethod=post></form>
         <input name=out value=side form=f>",
    );
    let all = "a=x+y%26z&b=on&d=2&h=%C3%BC&t=l1%0D%0Al2&s=2&s2=first+one&m=p&m=r";
    assert_eq!(sent(&doc, None), format!("{all}&out=side"));
    assert_eq!(sent(&doc, Some("go")), format!("{all}&go=1&out=side"));
    let other = doc.submission(id(&doc, "f"), Some(id(&doc, "go2")));
    assert_eq!((other.action.as_str(), other.post, other.encoding), ("/other", true, Encoding::Url));
}

#[test]
fn changes_and_going_back() {
    let mut doc = parse(
        "<form id=f><input id=a name=a value=1 maxlength=3><input type=radio name=r value=x id=x checked><input type=radio name=r value=y id=y>
         <select id=s name=s><option id=o1>1<option id=o2>2</select><textarea id=t name=t></textarea></form>",
    );
    doc.set_value(id(&doc, "a"), "2\n3");
    doc.set_checked(id(&doc, "y"), true);
    doc.set_checked(id(&doc, "o2"), true);
    doc.set_value(id(&doc, "t"), "a\r\nb\rc");
    assert_eq!(sent(&doc, None), "a=23&r=y&s=2&t=a%0D%0Ab%0D%0Ac");
    assert!(doc.is_checked(id(&doc, "o2")) && !doc.is_checked(id(&doc, "o1")) && !doc.is_checked(id(&doc, "x")));
    assert_eq!(doc.attr(id(&doc, "a"), "value"), Some("1"), "attributes stay");
    doc.set_value(id(&doc, "s"), "1");
    assert_eq!(doc.value(id(&doc, "s")), "1");
    doc.set_value(id(&doc, "s"), "none of them");
    assert_eq!(doc.value(id(&doc, "s")), "");
    doc.reset(id(&doc, "f"));
    assert_eq!(sent(&doc, None), "a=1&r=x&s=1&t=");
}

#[test]
fn bodies() {
    let mut doc = parse("<form id=f enctype=multipart/form-data method=POST><input name='a\"b' value='1\n2'><input type=file name=up></form>");
    let (kind, body) = doc.submission(id(&doc, "f"), None).body().unwrap();
    let line = kind.strip_prefix("multipart/form-data; boundary=").unwrap().to_string();
    let text = String::from_utf8(body).unwrap();
    assert!(text.starts_with(&format!("--{line}\r\nContent-Disposition: form-data; name=\"a%22b\"\r\n\r\n12\r\n--{line}\r\n")), "{text}");
    assert!(text.contains("name=\"up\"; filename=\"\"") && text.ends_with(&format!("--{line}--\r\n")));
    let a = doc.controls(id(&doc, "f"))[0];
    doc.set_value(a, &line);
    let (other, _) = doc.submission(id(&doc, "f"), None).body().unwrap();
    assert!(!other.ends_with(&line), "what someone types can't end a part");
}

#[test]
fn what_is_valid() {
    let mut doc = parse(
        "<form id=f><input id=a required><input id=b type=email value=x><input id=c type=checkbox required><button id=go formnovalidate>x</button></form>",
    );
    let f = id(&doc, "f");
    assert_eq!(doc.first_invalid(f, None), Some(id(&doc, "a")));
    assert_eq!(doc.first_invalid(f, Some(id(&doc, "go"))), None);
    doc.set_value(id(&doc, "a"), "x");
    assert_eq!(doc.first_invalid(f, None), Some(id(&doc, "b")));
    doc.set_value(id(&doc, "b"), "a@b");
    assert_eq!(doc.first_invalid(f, None), Some(id(&doc, "c")));
    doc.set_checked(id(&doc, "c"), true);
    assert_eq!(doc.first_invalid(f, None), None);
}

#[test]
fn labels_and_shown_values() {
    let doc = parse("<label id=l for=a>x</label><input id=a type=password value='aé'><label id=m><b>y</b><input type=checkbox id=c></label><textarea id=t>a\tb</textarea>");
    assert_eq!((doc.labelled(id(&doc, "l")), doc.labelled(id(&doc, "m"))), (Some(id(&doc, "a")), Some(id(&doc, "c"))));
    assert_eq!((doc.shown_value(id(&doc, "a")).as_str(), doc.shown_value(id(&doc, "t")).as_str()), ("••", "a\u{2003}b"));
}

#[test]
fn files() {
    let mut doc = parse("<form id=f enctype=multipart/form-data method=post><input name=a value=1><input type=file name=up id=up required multiple><input name=b value=2></form>");
    let (f, up) = (id(&doc, "f"), id(&doc, "up"));
    assert_eq!(doc.first_invalid(f, None), Some(up));
    let file = |name: &str, bytes: &[u8]| FormFile { id: 1, name: name.into(), content_type: "text/plain".into(), size: bytes.len() as u64, modified: 0.0, source: FileSource::Memory(bytes.into()) };
    doc.set_value(up, "x");
    doc.set_files(up, vec![file("a\".txt", b"one\n\xff"), file("b.txt", b"----DustFormBoundary")]);
    assert_eq!((doc.first_invalid(f, None), doc.value(up).as_str()), (None, "C:\\fakepath\\a\".txt"));
    let (kind, body) = doc.submission(f, None).body().unwrap();
    let line = kind.strip_prefix("multipart/form-data; boundary=").unwrap();
    assert_eq!(line, "----DustFormBoundary7x");
    let text = String::from_utf8_lossy(&body).replace(line, "LINE").replace("\r\n", "|");
    let expected = "--LINE|Content-Disposition: form-data; name=\"a\"||1|--LINE|Content-Disposition: form-data; name=\"up\"; filename=\"a%22.txt\"|Content-Type: text/plain||one\n\u{FFFD}|--LINE|Content-Disposition: form-data; name=\"up\"; filename=\"b.txt\"|Content-Type: text/plain||----DustFormBoundary|--LINE|Content-Disposition: form-data; name=\"b\"||2|--LINE--|";
    assert_eq!(text, expected);
    assert_eq!(sent(&doc, None), "a=1&up=a%22.txt&up=b.txt&b=2");
    doc.set_value(up, "");
    assert!(doc.files(up).is_empty());
    // A file that is gone is not sent as if it were empty.
    doc.set_files(up, vec![FormFile { source: FileSource::Disk("Z:/none/at/all".into()), ..file("c", b"") }]);
    assert!(doc.submission(f, None).body().is_err());
}
