//! Draws a page into a PNG file, without a window:
//!
//! `cargo run --example snapshot -- https://example.com page.png [width] [height] [scale]`

use dust_view::{Source, address, save_png, snapshot_with_log};

#[global_allocator]
static MEMORY: dust_view::Memory = dust_view::Memory;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(from), Some(to)) = (args.first(), args.get(1)) else {
        eprintln!("usage: snapshot <address or file> <out.png> [width] [height, 0 for all] [scale]");
        std::process::exit(2);
    };
    let path = std::path::absolute(from).ok().filter(|p| p.is_file());
    let Some(url) = path.and_then(|p| dust_view::Url::from_path(&p)).or_else(|| address(from)) else {
        eprintln!("{from} is not an address");
        std::process::exit(2);
    };
    let number = |i: usize, or: u32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let height = Some(number(3, 0)).filter(|&h| h > 0);
    let scale = args.get(4).and_then(|a| a.parse().ok()).unwrap_or(1.0);
    let result = snapshot_with_log(Source::Url(&url), number(2, 1000), height, scale, &mut |level, text| eprintln!("{level}: {text}")).and_then(|image| {
        save_png(&image, std::path::Path::new(to))?;
        Ok((image.width, image.height))
    });
    match result {
        Ok((width, height)) => println!("{to}: {width} x {height}"),
        Err(e) => {
            eprintln!("{}", e.message());
            std::process::exit(1);
        }
    }
}
