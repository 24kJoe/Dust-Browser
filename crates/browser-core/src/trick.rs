//! Pages that pretend to check whether someone is human, put a command into the clipboard, and ask them to paste it into Windows.

/// What starts programs or fetches them.
const RUNNERS: [&str; 17] = ["powershell", "pwsh", "cmd", "mshta", "wscript", "cscript", "rundll32", "regsvr32", "msiexec", "certutil", "bitsadmin", "curl", "conhost", "forfiles", "iex", "invoke-expression", "bash"];
/// Nobody writes these into a command that is meant honestly.
const PRETENCES: [&str; 7] = ["not a robot", "captcha", "cloudflare", "verification", "verify", "human", "ray id"];

/// Whether this must not reach the clipboard. `lured` says that the page asks people to open the Run box of Windows or something like it.
pub fn is_trap(text: &str, lured: bool) -> bool {
    // Carets, quotes and grave accents are put between letters to hide a word.
    let plain: String = text.chars().take(20_000).filter(|c| !matches!(c, '^' | '`' | '"' | '\'' | '+') && !c.is_control() || matches!(c, '\n' | '\t')).collect::<String>().to_lowercase();
    let words: Vec<&str> = plain.split(|c: char| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')' | '{' | '}' | ',')).filter(|w| !w.is_empty()).collect();
    let bare = |w: &str| { let w = w.rsplit(['\\', '/']).next().unwrap_or(w); w.strip_suffix(".exe").unwrap_or(w).to_owned() };
    let names: Vec<String> = words.iter().map(|w| bare(w)).collect();
    let runs = |name: &str| names.iter().any(|n| n == name);
    if !RUNNERS.iter().any(|r| runs(r)) {
        return false;
    }
    let has = |part: &str| plain.contains(part);
    let distant = has("http:") || has("https:") || has("hxxp") || words.iter().any(|w| w.starts_with(r"\\"));
    let shell = runs("powershell") || runs("pwsh");
    // "-w h", "-windowstyle hidden", "-win 1"
    let unseen = shell && words.windows(2).any(|w| is_short_for(w[0], "windowstyle", 1) && (w[1] == "1" || !w[1].is_empty() && "hidden".starts_with(w[1])));
    let coded = shell && words.windows(2).any(|w| (is_short_for(w[0], "encodedcommand", 1) || is_short_for(w[0], "ec", 2)) && w[1].len() >= 16 && w[1].chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '=')));
    let borrowed = distant && (runs("mshta") || runs("rundll32") || runs("regsvr32") || runs("msiexec") && words.iter().any(|w| matches!(*w, "/i" | "-i" | "/package" | "/qn" | "/q")) && lured);
    let fetched = distant && (runs("certutil") && has("urlcache") || runs("bitsadmin") && has("/transfer"));
    let window_less = runs("conhost") && has("--headless") || runs("cmd") && has("start /min") && (distant || shell);
    let pretends = PRETENCES.iter().any(|p| has(p)) && (distant || shell || has("iex") || runs("cmd"));
    unseen || coded || borrowed || fetched || window_less || pretends || lured
}

/// "-w" and "/win" for "windowstyle", as PowerShell takes every start of a name.
fn is_short_for(word: &str, name: &str, least: usize) -> bool {
    word.strip_prefix(['-', '/', '\u{2013}', '\u{2014}']).is_some_and(|w| w.len() >= least && name.starts_with(w))
}
