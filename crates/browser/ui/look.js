"use strict";
// Shared by the window and its popup: puts the chosen colours, shapes and letters on the page.
const FONTS = {
  dust: ["Dust", 'Manrope, "Segoe UI Variable Text", "Segoe UI", sans-serif'],
  system: [tr("Windows"), '"Segoe UI Variable Text", "Segoe UI", sans-serif'], rounded: [tr("Friendly"), '"Trebuchet MS", "Segoe UI", sans-serif'],
  soft: [tr("Soft"), 'Candara, "Segoe UI", sans-serif'], modern: [tr("Modern"), 'Bahnschrift, "Segoe UI", sans-serif'],
  classic: [tr("Classic"), 'Tahoma, Verdana, sans-serif'], book: [tr("Book"), '"Sitka Text", Georgia, serif'], elegant: [tr("Elegant"), '"Palatino Linotype", Constantia, Georgia, serif'], playful: [tr("Playful"), '"Comic Sans MS", "Segoe UI", sans-serif'],
  mono: [tr("Typewriter"), '"Cascadia Mono", Consolas, monospace'],
};
function paint({ dark, private: secret, colors, corners, font, frame, tabs, search_shadow = true, search_border = true, home_greeting = true, text_shadow = true, shine = null, light = false, bare = false }) {
  const root = document.documentElement;
  root.classList.add("painted");
  root.classList.toggle("dark", dark);
  root.classList.toggle("private-window", secret);
  root.classList.toggle("light-work", light);
  root.classList.toggle("bare-work", bare);
  root.dataset.searchShadow = String(search_shadow);
  root.dataset.searchBorder = String(search_border);
  root.dataset.homeGreeting = String(home_greeting);
  root.dataset.textShadow = String(text_shadow);
  Object.assign(root.dataset, { frame: frame ?? "float", tabs: tabs ?? "pill" });
  for (const [name, color] of Object.entries(colors)) root.style.setProperty(`--${name}`, color);
  // A private window keeps its own colours.
  if (shine && !secret) root.style.setProperty("--shine", shine); else root.style.removeProperty("--shine");
  root.style.setProperty("--r", `${corners}px`);
  // One of this computer's own. The program lets only names through that can't end the text here.
  root.style.setProperty("--font", font?.startsWith("own:") ? `"${font.slice(4)}", "Segoe UI Variable Text", "Segoe UI", sans-serif` : (FONTS[font] ?? FONTS.dust)[1]);
}

/** What a site can be allowed, in the order the program counts them: a name, a picture, and what each answer means. */
const rights = {
  Camera: [tr("Camera"), "\uE722"], Microphone: [tr("Microphone"), "\uE720"], Geolocation: [tr("Location"), "\uE707"], Notifications: [tr("Notifications"), "\uEA8F"],
  ClipboardRead: [tr("Clipboard"), "\uE77F"], MultipleDownloads: [tr("Several downloads"), "\uE896"], Popups: [tr("Pop-up windows"), "\uE8A7"], Sound: [tr("Sound"), "\uE767"],
};
/** What happens when nothing was chosen. */
const usually = kind => kind === "Sound" ? tr("On") : tr("Ask");
/** Whole minutes, so that nothing keeps moving while someone works. Only the last minute counts down. */
const timeLeft = ends => { const s = Math.max(0, Math.ceil((ends - Date.now()) / 1000)); return s > 60 ? tr("{0} min left", Math.ceil(s / 60)) : tr("{0} s left", s); };
const ago = seconds => {
  const past = Math.max(0, Date.now() / 1000 - seconds), words = new Intl.RelativeTimeFormat(LOCALE ?? "en", { numeric: "auto" });
  return past < 60 ? tr("just now") : past < 3600 ? words.format(-Math.floor(past / 60), "minute") : past < 86400 ? words.format(-Math.floor(past / 3600), "hour") : words.format(-Math.floor(past / 86400), "day");
};

// Files, in the list of downloads and on its page.
const FILE_KINDS = [
  ["\uE8B9", "pink", /\.(jpe?g|png|gif|webp|avif|heic|bmp|svg|ico|tiff?|psd)$/i], ["\uE714", "purple", /\.(mp4|mkv|webm|mov|avi|m4v|wmv)$/i], ["\uEC4F", "teal", /\.(mp3|wav|flac|m4a|ogg|opus|aac)$/i],
  ["\uE8B7", "yellow", /\.(zip|rar|7z|tar|gz|xz|iso|cab)$/i], ["\uE8A5", "red", /\.pdf$/i], ["\uE9F9", "green", /\.(xlsx?|csv|ods)$/i], ["\uE8A5", "blue", /\.(docx?|odt|txt|rtf|md|pptx?|epub)$/i],
  ["\uECAA", "grey", /\.(exe|msi|msix|bat|cmd|ps1|jar)$/i], ["\uE943", "grey", /\.(js|ts|json|html?|css|py|rs|c|cpp|java|xml)$/i],
];
const fileKind = name => FILE_KINDS.find(([, , names]) => names.test(name)) ?? ["\uE7C3", "grey"];
/** How far a file is, or how it ended. */
function fileAbout(f) {
  if (f.missing) return tr("Moved or deleted");
  const goes = f.active && !f.paused && !f.asks && f.speed > 0, left = goes && f.total > 0 ? (f.total - f.received) / f.speed : 0;
  return [f.status, goes ? tr("{0} MB/s", (f.speed / 1e6).toFixed(1)) : "",
    left ? left < 60 ? tr("{0} seconds left", Math.ceil(left)) : left < 3600 ? tr("{0} minutes left", Math.ceil(left / 60)) : tr("{0} hours left", (left / 3600).toFixed(1)) : "",
    f.active ? "" : new Date(f.at * 1000).toLocaleTimeString(LOCALE, { timeStyle: "short" })].filter(Boolean).join(" · ");
}
