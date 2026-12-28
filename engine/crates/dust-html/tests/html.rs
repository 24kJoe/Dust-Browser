use dust_html::{Document, MAX_DEPTH, Token, Tokenizer, decode_entities, parse};

fn body(html: &str) -> String {
    let doc = parse(html);
    let whole = doc.to_html(doc.body().unwrap());
    whole.strip_prefix("<body>").unwrap().strip_suffix("</body>").unwrap().to_string()
}

#[test]
fn adds_the_missing_parts_of_a_page() {
    let doc = parse("<title>Hi</title><p>One");
    assert_eq!(doc.to_html(Document::ROOT), "<html><head><title>Hi</title></head><body><p>One</p></body></html>");
    let doc = parse("");
    assert_eq!(doc.to_html(Document::ROOT), "<html><head></head><body></body></html>");
}

#[test]
fn reads_a_whole_page() {
    let doc = parse(
        "<!DOCTYPE html>\n<html lang=en>\n<head>\n<meta charset=utf-8><title> A \n page </title>\n<style>a > b { }</style>\n</head>\n<body class='x y'>\n<h1 id=top>Hello</h1></body>\n</html>\n",
    );
    assert_eq!(doc.title().as_deref(), Some("A page"));
    assert_eq!(doc.attr(doc.html().unwrap(), "lang"), Some("en"));
    assert!(doc.element(doc.body().unwrap()).unwrap().has_class("y"));
    assert_eq!(doc.text_content(doc.by_id("top").unwrap()), "Hello");
    assert_eq!(doc.text_content(doc.find("style").unwrap()), "a > b { }");
}

#[test]
fn attributes_in_all_their_forms() {
    let mut tokens = Tokenizer::new("<A HREF=a/b?x=1&copy=2 title=\"a &amp; b\" data-x='1' hidden href=again/>");
    let Some(Token::Start { name, attrs, .. }) = tokens.next() else { panic!() };
    assert_eq!(name, "a");
    let attrs: Vec<_> = attrs.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect();
    assert_eq!(attrs, [("href", "a/b?x=1&copy=2"), ("title", "a & b"), ("data-x", "1"), ("hidden", "")]);
}

#[test]
fn entities() {
    assert_eq!(decode_entities("&lt;&eacute;&#233;&#xE9;&hellip;&#150; &nope; & &amp", false), "<ééé…– &nope; & &");
    assert_eq!(decode_entities("&#0;&#xD800;&#99999999999;", false), "\u{fffd}\u{fffd}\u{fffd}");
    assert_eq!(decode_entities("&notit;", false), "¬it;");
}

#[test]
fn script_and_style_are_not_markup() {
    assert_eq!(body("<p>a<script>if (a<b) '</p>' + \"<b>\"</SCRIPT >b"), "<p>a<script>if (a<b) '</p>' + \"<b>\"</script>b</p>");
}

#[test]
fn elements_that_end_by_themselves() {
    assert_eq!(body("<p>1<p>2<div>3</div>"), "<p>1</p><p>2</p><div>3</div>");
    assert_eq!(body("<ul><li>1<li>2<ul><li>3</ul><li>4</ul>"), "<ul><li>1</li><li>2<ul><li>3</li></ul></li><li>4</li></ul>");
    assert_eq!(body("<dl><dt>a<dd>b<dt>c</dl>"), "<dl><dt>a</dt><dd>b</dd><dt>c</dt></dl>");
    assert_eq!(body("a<br>b</br>c<img src=x>d"), "a<br>b<br>c<img src=\"x\">d");
}

#[test]
fn tables() {
    assert_eq!(
        body("<table><tr><td>1<td>2<tr><td>3</table>after"),
        "<table><tbody><tr><td>1</td><td>2</td></tr><tr><td>3</td></tr></tbody></table>after"
    );
    assert_eq!(body("<table>lost<tr><td>1</table>"), "lost<table><tbody><tr><td>1</td></tr></tbody></table>");
    assert_eq!(
        body("<table><tr><td><table><tr><td>in</table>out</table>"),
        "<table><tbody><tr><td><table><tbody><tr><td>in</td></tr></tbody></table>out</td></tr></tbody></table>"
    );
}

#[test]
fn wrongly_nested_formatting() {
    assert_eq!(body("<b>1<i>2</b>3</i>4"), "<b>1<i>2</i></b><i>3</i>4");
    assert_eq!(body("<b>1<p>2</b>3</p>"), "<b>1</b><p><b>2</b>3</p>");
    assert_eq!(body("<div>1</span>2</div></div>3"), "<div>12</div>3");
}

#[test]
fn broken_input_still_gives_a_tree() {
    for html in ["<", "</", "<!", "<!--", "<a", "<a b", "<a b=", "<a b='", "&", "&#", "&#x", "<!doctype", "a<b", "<é>", "</é>", "<a é='ü"] {
        parse(html);
    }
    assert_eq!(body("1 < 2 <3"), "1 &lt; 2 &lt;3");
}

#[test]
fn depth_is_limited() {
    let doc = parse(&format!("{}x{}y", "<div>".repeat(5000), "</div>".repeat(5000)));
    let deepest = doc.descendants(Document::ROOT).map(|n| doc.ancestors(n).count()).max().unwrap();
    assert!(deepest <= MAX_DEPTH + 3, "{deepest}");
    // The end tags still belong to the right elements.
    let last = *doc.children(doc.body().unwrap()).last().unwrap();
    assert_eq!(doc.text(last), Some("y"));
}
