//! What a page gets in place of something that Dust stops, so that it goes on as if nothing were missing, and what the lists' rules for single sites may do.
//! All of it is written here. The lists only say which one belongs where, and with which names and values.

use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
use base64::{Engine as _, engine::general_purpose::STANDARD};

/// The names that the lists have for an action, and Dust's own name for it.
const ACTS: [(&str, &[&str]); 38] = [
    ("aopr", &["abort-on-property-read.js", "aopr.js"]), ("aopw", &["abort-on-property-write.js", "aopw.js"]), ("aost", &["abort-on-stack-trace.js", "aost.js"]),
    ("acs", &["abort-current-script.js", "acs.js", "abort-current-inline-script.js", "acis.js"]), ("set", &["set-constant.js", "set.js"]),
    ("nostif", &["prevent-setTimeout.js", "nostif.js", "no-setTimeout-if.js", "setTimeout-defuser.js"]), ("nosiif", &["prevent-setInterval.js", "nosiif.js", "no-setInterval-if.js", "setInterval-defuser.js"]),
    ("stb", &["adjust-setTimeout.js", "nano-stb.js", "nano-setTimeout-booster.js"]), ("sib", &["adjust-setInterval.js", "nano-sib.js", "nano-setInterval-booster.js"]),
    ("aeld", &["addEventListener-defuser.js", "aeld.js", "prevent-addEventListener.js"]), ("nowoif", &["prevent-window-open.js", "nowoif.js", "no-window-open-if.js", "window.open-defuser.js"]),
    ("fetch", &["prevent-fetch.js", "no-fetch-if.js"]), ("xhr", &["prevent-xhr.js", "no-xhr-if.js"]), ("json", &["json-prune.js"]), ("jsonf", &["json-prune-fetch-response.js"]), ("jsonx", &["json-prune-xhr-response.js"]),
    ("ra", &["remove-attr.js", "ra.js"]), ("rc", &["remove-class.js", "rc.js"]), ("rmnt", &["remove-node-text.js", "rmnt.js"]), ("noeval", &["noeval.js", "silent-noeval.js"]), ("noevalif", &["prevent-eval-if.js", "noeval-if.js"]),
    ("nobab", &["nobab.js", "prevent-bab.js"]), ("nofab", &["nofab.js", "prevent-fab.js"]), ("popads", &["popads-dummy.js", "popads.net.js"]), ("local", &["set-local-storage-item.js"]), ("session", &["set-session-storage-item.js"]),
    ("cookie", &["set-cookie.js"]), ("uncookie", &["remove-cookie.js", "cookie-remover.js"]), ("nowebrtc", &["nowebrtc.js"]), ("cookier", &["set-cookie-reload.js"]), ("adblockdefuser", &["prevent-fuckadblock.js"]),
    ("noinner", &["prevent-innerHTML.js"]), ("norefresh", &["prevent-refresh.js", "refresh-defuser.js"]), ("setattr", &["set-attr.js"]), ("noraf", &["prevent-requestAnimationFrame.js", "norafif.js", "no-requestAnimationFrame-if.js"]),
    ("nonewtab", &["disable-newtab-links.js"]), ("spoofcss", &["spoof-css.js"]), ("swap", &["trusted-replace-argument.js", "trusted-rpla.js"]),
];

/// What the actions above need. It goes in front of a page's own rules.
pub const ACT: &str = include_str!("../stand/act.js");
/// Lets a press go on to the film below something that is only there to catch it.
pub const VEIL: &str = include_str!("../stand/veil.js");
/// Undoes what sites put in someone's way when they notice a blocker.
pub const WALL: &str = include_str!("../stand/wall.js");
/// Carries out the rules of the lists that are more than a style.
pub const STEPS: &str = include_str!("../stand/steps.js");
/// The same as `WALL` for players of another site, which Dust's own script does not reach. A film in such a frame is there to be watched.
pub const WALL_INSIDE: &str = "if (veil) shields(veil.hide);\nif (window !== top && /^https?:$/.test(location.protocol)) { let near = true; try { near = !!top.document; } catch { near = false; } if (!near) walls(() => true); }\n";

const ADSENSE: &str = include_str!("../stand/adsense.js");
const GPT: &str = include_str!("../stand/gpt.js");
const ANALYTICS: &str = include_str!("../stand/analytics.js");
const IMA: &str = include_str!("../stand/ima.js");
const PREBID: &str = include_str!("../stand/prebid.js");
const CALM: &str = include_str!("../stand/calm.js");
const TAM: &str = include_str!("../stand/tam.js");
/// A picture of this size in which nothing can be seen.
fn clear_picture(width: u16, height: u16) -> Vec<u8> {
    let [w, h] = [width.to_le_bytes(), height.to_le_bytes()];
    let mut all = b"GIF89a".to_vec();
    all.extend([w[0], w[1], h[0], h[1], 0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    all.extend([0x21, 0xf9, 4, 1, 0, 0, 0, 0, 0x2c, 0, 0, 0, 0, w[0], w[1], h[0], h[1], 0, 2]);
    // Codes of three bits: 4 starts anew, so that they never get longer, 0 is one point, and 5 ends it.
    let mut codes = Vec::new();
    for left in (1..=u32::from(width) * u32::from(height)).rev().step_by(2) {
        codes.extend(if left > 1 { &[4, 0, 0][..] } else { &[4, 0][..] });
    }
    codes.push(5);
    let mut bytes = vec![0u8; (codes.len() * 3).div_ceil(8)];
    for (i, code) in codes.iter().enumerate() {
        for bit in (0..3).filter(|bit| code >> bit & 1 == 1) {
            bytes[(i * 3 + bit) / 8] |= 1 << ((i * 3 + bit) % 8);
        }
    }
    for part in bytes.chunks(255) {
        all.push(part.len() as u8);
        all.extend(part);
    }
    all.extend([0, 0x3b]);
    all
}

/// Pages ask how large a picture is to learn whether it was swapped. One that is a point by its name stays one.
fn picture_for(path: &str) -> Vec<u8> {
    let name = path.rsplit('/').next().unwrap_or_default().to_ascii_lowercase();
    let is_picture = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".avif"].iter().any(|end| name.ends_with(end));
    let is_point = ["pixel", "1x1", "blank", "clear", "spacer", "beacon", "track", "transparent"].iter().any(|word| name.contains(word));
    let side = if is_picture && !is_point { 16 } else { 1 };
    clear_picture(side, side)
}

/// Files that only leave a mark behind, so that the page can see whether they ran. Whatever else they load is judged by itself.
/// Elsewhere only names count that no advertiser has.
pub fn is_lure(url: &str, same_site: bool) -> bool {
    let name = url.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_ascii_lowercase();
    let name = name.strip_suffix(".js").map(|n| n.strip_suffix(".min").unwrap_or(n));
    name.is_some_and(|n| matches!(n, "google-adsense" | "ads-prebid" | "advertisement" | "advertisements" | "wp-banners") || same_site && matches!(n, "ads" | "ad" | "advert" | "adverts" | "adsense" | "adsbygoogle" | "show_ads" | "show-ads" | "adframe" | "banner" | "banners" | "ad-banner"))
}
const NO_FILM: &str = r#"<?xml version="1.0" encoding="UTF-8"?><VAST version="3.0"></VAST>"#;
const PAGE: &str = "<!DOCTYPE html><html><head><title></title></head><body></body></html>";

/// Names that the lists use for whole files.
const FILES: [(&str, &[&str], MimeType, &str); 15] = [
    ("noop.js", &["noopjs", "blank-js"], MimeType::ApplicationJavascript, "(function(){})();"), ("noop.txt", &["nooptext", "blank-text", "empty"], MimeType::TextPlain, ""), ("noop.html", &["noopframe"], MimeType::TextHtml, PAGE), ("noop.css", &["noopcss"], MimeType::TextCss, ""),
    ("noop-vast3.xml", &["noopvast-3.0"], MimeType::TextXml, NO_FILM), ("google-ima.js", &["google-ima3"], MimeType::ApplicationJavascript, IMA),
    ("googlesyndication_adsbygoogle.js", &["googlesyndication.com/adsbygoogle.js", "googlesyndication-adsbygoogle"], MimeType::ApplicationJavascript, ADSENSE), ("googletagservices_gpt.js", &["googletagservices.com/gpt.js", "googletagservices-gpt"], MimeType::ApplicationJavascript, GPT),
    ("google-analytics_analytics.js", &["google-analytics.com/analytics.js", "google-analytics", "google-analytics.com"], MimeType::ApplicationJavascript, ANALYTICS), ("googletagmanager_gtm.js", &["googletagmanager.com/gtm.js", "googletagmanager-gtm", "googletagmanager.com"], MimeType::ApplicationJavascript, ANALYTICS),
    ("prebid-ads.js", &["prebid.js"], MimeType::ApplicationJavascript, PREBID), ("fuckadblock.js-3.2.0", &["nofab-file.js"], MimeType::ApplicationJavascript, CALM), ("nobab2.js", &["nobab2-file"], MimeType::ApplicationJavascript, "(function(){})();"),
    ("amazon_apstag.js", &["amazon-apstag"], MimeType::ApplicationJavascript, TAM), ("google-analytics_ga.js", &["google-analytics.com/ga.js", "google-analytics-ga"], MimeType::ApplicationJavascript, ANALYTICS),
];

pub(crate) fn resources() -> Vec<Resource> {
    let make = |name: &str, aliases: &[&str], kind: MimeType, content: String| Resource { name: name.to_owned(), aliases: aliases.iter().map(|&a| a.to_owned()).collect(), kind: ResourceType::Mime(kind), content, dependencies: Vec::new(), permission: PermissionMask::default() };
    let acts = ACTS.iter().map(|(own, names)| {
        let what = match *own { "jsonf" | "jsonx" => "json", "noevalif" => "noeval", "cookier" => "cookie", "adblockdefuser" => "nofab", own => own };
        make(names[0], &names[1..], MimeType::ApplicationJavascript, STANDARD.encode(format!("function dust_{own}(...all) {{ act(\"{what}\", all); }}")))
    });
    let files = FILES.iter().map(|(name, aliases, kind, text)| make(name, aliases, kind.clone(), STANDARD.encode(text)));
    let dots = [("1x1.gif", ["1x1-transparent.gif", "1x1"], 1, 1), ("2x2.png", ["2x2-transparent.png", "2x2"], 2, 2), ("3x2.png", ["3x2-transparent.png", "3x2"], 3, 2), ("32x32.png", ["32x32-transparent.png", "32x32"], 32, 32)];
    acts.chain(files).chain(dots.into_iter().map(|(name, aliases, w, h)| make(name, &aliases, MimeType::ImageGif, STANDARD.encode(clear_picture(w, h))))).collect()
}

/// What to answer in place of something that was stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instead {
    pub kind: String,
    pub bytes: Vec<u8>,
}

impl Instead {
    fn new(kind: &str, bytes: &[u8]) -> Self {
        Self { kind: kind.to_owned(), bytes: bytes.to_vec() }
    }

    /// From the way that the filter engine writes it down: "data:kind;base64,...".
    pub(crate) fn read(data: &str) -> Option<Self> {
        let (kind, coded) = data.strip_prefix("data:")?.split_once(";base64,")?;
        Some(Self { kind: kind.to_owned(), bytes: STANDARD.decode(coded).ok()? })
    }

    /// A page that reads such a file instead of running it looks at how much there is.
    pub(crate) fn filled(mut self, kind: &str) -> Self {
        if kind == "xmlhttprequest" && self.kind.contains("javascript") && self.bytes.len() < 90_000 {
            self.bytes.push(b'\n');
            self.bytes.resize(90_000, b' ');
        }
        self
    }

    /// When no rule says which. Pages look whether such things arrive to learn whether advertisements are stopped, so something arrives, with nothing in it.
    /// `word` is the kind that filter lists have for the request.
    pub fn usual(url: &str, word: &str) -> Option<Self> {
        let path = url.split(['?', '#']).next().unwrap_or_default();
        let known = [("adsbygoogle.js", ADSENSE), ("/gpt.js", GPT), ("/ima3.js", IMA), ("/ima3_dai.js", IMA), ("/apstag.js", TAM), ("/analytics.js", ANALYTICS), ("/prebid.js", PREBID), ("/fuckadblock.js", CALM), ("/blockadblock.js", CALM)];
        let own = known.iter().find(|(end, _)| path.ends_with(end)).map(|(_, text)| Self::new("application/javascript", text.as_bytes()));
        match word {
            "script" => own.or_else(|| Some(Self::new("application/javascript", b""))),
            "image" => Some(Self::new("image/gif", &picture_for(path))),
            "subdocument" => Some(Self::new("text/html", PAGE.as_bytes())),
            "xmlhttprequest" => own.or_else(|| Some(Self::new("text/plain", b""))),
            _ => None,
        }
    }
}
