//! The words of a PDF. The file comes from a website, so a broken one may end only the thread that reads it.

/// Also the name by which a failure in it is known not to be one of Dust.
pub const THREAD: &str = "reads a pdf";
const MOST_LETTERS: usize = 500_000;

/// Reads the file in the background, and gives nothing when it holds no words, as with scanned paper.
pub fn read(bytes: Vec<u8>, then: impl FnOnce(String) + Send + 'static) {
    let (say, hear) = std::sync::mpsc::channel();
    let reading = std::thread::Builder::new().name(THREAD.into()).stack_size(16 << 20).spawn(move || {
        let words = pdf_extract::extract_text_from_mem(&bytes).unwrap_or_default();
        let _ = say.send(words);
    });
    std::thread::spawn(move || {
        // One that never ends is left behind. It cannot hold up the question.
        let words = if reading.is_ok() { hear.recv_timeout(std::time::Duration::from_secs(20)).unwrap_or_default() } else { String::new() };
        then(tidy(&words).chars().take(MOST_LETTERS).collect());
    });
}

fn tidy(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let mut empty = 0;
    for line in words.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        empty = if line.is_empty() { empty + 1 } else { 0 };
        if empty < 2 {
            out += &line;
            out.push('\n');
        }
    }
    out.trim().to_owned()
}
