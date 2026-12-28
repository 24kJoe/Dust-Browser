//! Loads an address and says what came back: `cargo run -p dust-net --example get -- https://example.com`
use dust_net::{Request, Url, decode_text, fetch};

fn main() {
    for address in std::env::args().skip(1) {
        let start = std::time::Instant::now();
        let Some(url) = Url::parse(&address) else {
            println!("{address}: not an address");
            continue;
        };
        match fetch(&Request::new(url)) {
            Ok(r) => println!("{}: {} {}, {} bytes, {} characters, {:?}", r.url, r.status, r.content_type, r.body.len(), decode_text(&r.body, &r.content_type).chars().count(), start.elapsed()),
            Err(e) => println!("{address}: {e} ({:?})", start.elapsed()),
        }
    }
}
