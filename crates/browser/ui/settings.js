"use strict";
// The settings: sections on the left, one at a time, and a search that looks through all of them.
// The page is drawn once; after that every control only follows the state, so nothing jumps and the keyboard stays where it is.

let settingsAt = "look", settingsWords = "", follows = [], rules = null;
const choose = (name, value) => send("choose", { choice: { [name]: value } });
const change = (name, value = null) => send("rules", { change: value === null ? name : { [name]: value } });
const follow = (node, does) => { follows.push(does); does(state.settings); return node; };

/** One line: what it is, what it means, and the control. `words` are other names people may search for. */
const option = (label, text, control, words = "") => {
  const node = el("div", { className: "option" }, el("div", { className: "words" }, el("span", { textContent: label }), ...(text ? [el("small", { textContent: text })] : [])), ...[control].flat().filter(Boolean));
  node.dataset.words = `${label} ${text} ${words}`.toLowerCase();
  for (const c of node.querySelectorAll("input, select")) c.ariaLabel ||= label;
  return node;
};
const onOff = (label, read, change) => { const node = toggle(label, false, e => change(e.target.checked)); return follow(node, s => { node.checked = read(s); }); };
const list = (items, read, change, id = "") => {
  const node = pickOne("", items, change, { id });
  // A value from somewhere else, such as a length typed by hand, is shown too.
  return follow(node, s => { const now = String(read(s)); if (![...node.options].some(o => o.value === now)) node.append(el("option", { value: now, textContent: now })); node.value = now; });
};
const segments = (label, items, read, change) => { const node = segmented(label, items, change); return follow(node, s => { node.mark(read(s)); }); };
const minutesOf = n => n === 60 ? tr("1 hour") : n > 60 && n % 60 === 0 ? tr("{0} hours", n / 60) : tr("{0} minutes", n);
const levels = { Off: tr("Nothing is held back. Sites can follow you from one to the next."), Basic: tr("Holds back only known harmful trackers."), Balanced: tr("Holds back trackers from sites you haven't visited. Most sites work as usual."), Strict: tr("Holds back most trackers. Some sites may not work properly.") };

const sections = {
  look: [tr("Appearance"), "\uE790", () => [
    option(tr("Language"), tr("The language of Dust, and of the pages it translates for you."), list([["", tr("Like Windows")], ["en", "English"], ["ar", "العربية"], ["es", "Español"]], s => s.language ?? "", v => choose("language", v || null), "language"), "language لغة اللغة idioma lengua english arabic spanish translate"),
    option(tr("Theme"), tr("Private windows are always dark."), segments(tr("Theme"), [["System", tr("Windows")], ["Light", tr("Light")], ["Dark", tr("Dark")]], s => s.theme, theme => send("set_theme", { theme })), "dark mode night light color"),
    option(tr("Size of pages"), tr("Every page starts at this size. The menu still changes one page."), list([50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300].map(n => [n, `${n}%`]), s => s.zoom, v => choose("zoom", Number(v)), "zoom"), "zoom text larger smaller font"),
    option(tr("Bookmarks bar"), tr("A row with your bookmarks below the toolbar."), onOff(tr("Bookmarks bar"), () => state.look.bookmarks_bar, on => setLook(l => { l.bookmarks_bar = on; })), "favorites"),
    option(tr("Full address"), tr("Shows the whole address of a page. Otherwise only the name of its site."), onOff(tr("Full address"), () => state.look.full_address, on => setLook(l => { l.full_address = on; })), "url link path address bar العنوان الرابط dirección"),
    option(tr("Colors, letters and toolbar"), tr("Choose colors, corners, a picture, and which buttons you see."), button(tr("Customize"), () => openPanel("customize")), "theme font background wallpaper buttons customize"),
  ]],
  home: [tr("Homepage and startup"), "\uE80F", () => [
    option(tr("Reopen the tabs from last time"), tr("Otherwise Dust starts with the homepage."), onOff(tr("Reopen the tabs from last time"), s => s.restore, on => send("set_restore", { on })), "startup session continue restore"),
    option(tr("Frequently visited sites"), tr("Shown on the homepage, never in private windows."), onOff(tr("Frequently visited sites"), s => s.frequent, on => send("set_frequent", { on })), "top sites new tab"),
    option(tr("Bookmarks on the homepage"), "", onOff(tr("Bookmarks on the homepage"), () => state.look.home_bookmarks, on => setLook(l => { l.home_bookmarks = on; })), "favorites new tab"),
    option(tr("Clock"), "", onOff(tr("Clock"), () => state.look.clock, on => setLook(l => { l.clock = on; })), "time date new tab"),
  ]],
  search: [tr("Search"), "\uE721", () => [
    option(tr("Search engine"), tr("Used by the address bar and the homepage."), list(state.settings.engines.map(n => [n, n]), s => s.engine, name => send("set_search", { name }), "engine"), "google bing duckduckgo brave default"),
    option(tr("In private windows"), tr("Google often asks new private windows to prove they aren't a robot. Another engine rarely does."), list([["", tr("The same engine")], ...state.settings.engines.map(n => [n, n])], s => s.private_engine ?? "", name => send("set_private_search", { name: name || null }), "private-engine"), "incognito robot captcha engine"),
    option(tr("Suggest searches while I type"), tr("What you type goes to your search engine without cookies. Addresses, mail addresses and long numbers are not sent, and private windows send nothing. Brave Search gives none."), onOff(tr("Suggest searches while I type"), s => s.live, on => send("set_live_search", { on })), "autocomplete suggestions live"),
  ]],
  tabs: [tr("Tabs and memory"), "\uE7C4", () => {
    const after = list([5, 15, 30, 60, 120, 360].map(n => [n, minutesOf(n)]), s => s.sleep_after, v => choose("sleep_after", Number(v)), "sleep-after");
    follow(after, s => { after.disabled = !s.sleep; });
    return [
      option(tr("Put unused tabs to sleep"), tr("Saves memory and battery. Pinned tabs, and tabs with sound or a download, stay awake."), onOff(tr("Put unused tabs to sleep"), s => s.sleep, on => send("set_sleep", { on })), "memory performance battery ram saver"),
      option(tr("Sleep after"), tr("Counted from when you last saw the tab. A page that sleeps for half an hour is closed if nothing would be lost, and loads again where you were."), after, "memory performance minutes"),
      option(tr("Lighter videos on YouTube"), tr("For computers that get hot or stutter: asks for a format that nearly every graphics card can play by itself. The sharpest is then 1080p. Counts from the next page on."), onOff(tr("Lighter videos on YouTube"), s => s.light_films, on => choose("light_films", on)), "h264 vp9 av1 codec performance cpu gpu battery video"),
    ];
  }],
  focus: [tr("Focus mode"), "\uE7B3", () => [
    option(tr("Usual length"), tr("Each start remembers what you chose last."), list([[15, "15 minutes"], [25, "25 minutes"], [50, "50 minutes"], [90, "90 minutes"], [0, tr("No limit")]], s => s.focus_minutes, v => choose("focus_minutes", Number(v)), "focus-minutes"), "timer pomodoro time concentration"),
    option(tr("Stay on one site"), tr("Ask before any other site opens."), onOff(tr("Stay on one site"), s => s.focus_stay, on => choose("focus_stay", on)), "block distraction"),
    option(tr("Mute the other tabs"), tr("Their sound comes back afterwards."), onOff(tr("Mute the other tabs"), s => s.focus_hush, on => choose("focus_hush", on)), "sound silent"),
    option(tr("Rounds, closed sites and statistics"), tr("They have a page of their own, together with screen time."), button(tr("Open screen time"), () => { timeAt = "focus"; send("show_view", { name: "time" }); }), "pomodoro break limit block screen time"),
    option(tr("Start now"), keyHints["Ctrl+Shift+F"] === "" ? "" : tr("Or press {0} in any tab.", keyHints["Ctrl+Shift+F"] ?? "Ctrl+Shift+F"), button(tr("Focus on this tab"), () => send("shortcut", { name: "focus_mode" }))),
  ]],
  downloads: [tr("Downloads"), "\uE896", () => {
    const place = el("small", { className: "path", dir: "ltr" }), usual = button(tr("Use the usual folder"), () => send("download_folder", { change: false }));
    follow(place, s => { place.textContent = s.folder ?? ""; usual.hidden = !s.own_folder; });
    const folder = option(tr("Folder"), "", [usual, button(tr("Change"), () => send("download_folder", { change: true }))], "location save path directory");
    folder.querySelector(".words").append(place);
    return [folder,
      option(tr("Ask where to save each file"), "", onOff(tr("Ask where to save each file"), s => s.ask_download, on => choose("ask_download", on)), "location prompt"),
      option(tr("Downloaded files"), "", button(tr("Show the list"), () => send("show_downloads")))];
  }],
  privacy: [tr("Privacy"), "\uEA18", () => {
    const about = el("small");
    const level = option(tr("Tracking prevention"), "", segments(tr("Tracking prevention"), Object.keys(levels).map(n => [n, tr(n)]), s => s.tracking, v => choose("tracking", v)), "trackers ads privacy strict balanced basic");
    level.classList.add("tall");
    level.querySelector(".words").append(follow(about, s => { about.textContent = levels[s.tracking]; }));
    return [level,
      option(tr("Secure connections"), tr("Always on. Dust asks every site for a secure connection first, and warns you before it opens one without."), null, "https encryption lock ssl"),
      option(tr("Dangerous sites and files"), tr("Always on. The engine checks them with Microsoft SmartScreen, which receives the addresses it checks."), null, "malware phishing safe browsing smartscreen"),
      option(tr("What sites may do"), tr("Camera, location, notifications, sound and more."), button(tr("Site permissions"), () => openSection("sites"))),
      option(tr("What Dust remembers"), tr("History, cookies and files."), button(tr("Delete browsing data"), () => openSection("clear")), "clear")];
  }],
  shield: [tr("Ads and unwanted pages"), "\uF140", () => {
    const made = el("small"), update = button(tr("Update now"), () => { update.disabled = true; send("shield_update"); }), free = el("div", { id: "ads-on" });
    const lists = option(tr("Lists"), "", update, "easylist filters update");
    lists.querySelector(".words").append(follow(made, s => { update.disabled = s.shield_busy || !s.block_ads; made.textContent = s.shield_busy ? tr("Fetching the newest lists") : s.shield_at ? tr("EasyList, EasyPrivacy, Liste AR, uBlock and a list of betting sites. Updated {0}.", ago(s.shield_at)) : tr("They couldn't be fetched yet. Dust tries again at the next start."); }));
    const add = el("input", { className: "box", placeholder: tr("Address of a site"), ariaLabel: tr("Address of a site"), autocomplete: "off", spellcheck: false, dir: "ltr" });
    const addForm = el("form", { className: "limit-new" }, add, el("button", { type: "submit", className: "primary", textContent: tr("Add") }));
    addForm.onsubmit = e => { e.preventDefault(); if (add.value.trim()) { send("ads_free", { site: add.value }); add.value = ""; } };
    const rules = el("textarea", { id: "own-filters", className: "box", rows: 6, dir: "ltr", spellcheck: false, ariaLabel: tr("Your own rules"), placeholder: "||ads.example.com^\nexample.com##.banner\n@@||example.com/player^" }), said = el("small", { id: "own-said", role: "status" });
    const own = el("div", { className: "own-rules" }, el("h2", { textContent: tr("Your own rules") }), el("p", { textContent: tr("One on each line, written as for uBlock Origin or AdGuard. They come before the lists.") }), rules, el("div", { className: "actions" }, button(tr("Save"), () => send("set_filters", { text: rules.value }), "primary"), said));
    send("filters");
    let shown = null;
    follow(free, s => {
      if (shown === (shown = s.ads_on.join())) return;
      free.replaceChildren(...(s.ads_on.length ? [...s.ads_on.map(host => option(host, "", button(tr("Block again"), () => send("ads_off", { host }))))] : []));
    });
    return [
      option(tr("Block ads and trackers"), tr("Pages load faster and use less memory. The lock in the address bar shows what was stopped, and lets one site show everything."), onOff(tr("Block ads and trackers"), s => s.block_ads, on => choose("block_ads", on)), "adblock advertisement banner tracker"),
      option(tr("Stop pages from sending you elsewhere"), tr("Part of the same switch. A click on a player opens nothing but the video. Betting sites and advertisers never open by themselves, and Dust asks before it opens a window you may not have wanted."), null, "popup popunder redirect betting gambling casino video"),
      el("div", { id: "stopped", className: "facts" }),
      option(tr("How much is stopped"), tr("Strict also closes windows that Dust would otherwise ask about. If a site stops working, choose less or turn protection off there."), list([[0, tr("Ads only")], [1, tr("Ads and trackers")], [2, tr("Strict")]], s => s.ads_level, v => choose("ads_level", Number(v)), "ads-level"), "protection level basic standard strict tracker"),
      option(tr("Go past pages between links"), tr("Google, Facebook, YouTube and others show one before they open a link. Dust goes where the link says at once. Waiting pages that hide where they lead can't be passed."), onOff(tr("Go past pages between links"), s => s.skip_between, on => choose("skip_between", on)), "redirect skip link shortener wait"),
      lists, own, el("div", {}, el("h2", { textContent: tr("Sites that may show ads") }), el("p", { textContent: tr("Nothing is stopped there.") }), addForm), free];
  }],
  sites: [tr("Site permissions"), "\uE8D7", () => {
    const own = el("div", { id: "site-rules" });
    change("look");
    return [
      ...Object.entries(rights).map(([kind, [name, glyph]]) => {
        const sound = kind === "Sound";
        const pick = pickOne("", [["ask", sound ? tr("On") : kind === "Popups" ? tr("Ask when one is blocked") : tr("Ask first")], ["block", sound ? tr("Off") : tr("Block")]], v => change("everywhere", { kind, block: v === "block" }));
        pick.dataset.kind = kind;
        const node = option(name, "", pick, "permission allow block all sites");
        node.prepend(el("span", { className: "icon", ariaHidden: "true", textContent: glyph }));
        return node;
      }), own];
  }],
  notices: [tr("Notifications"), "\uEA8F", () => {
    noticeRows = el("div", { id: "notice-sites" });
    change("look");
    noticeAsk = toggle(tr("Sites may ask"), true, e => change("everywhere", { kind: "Notifications", block: !e.target.checked }));
    return [
      option(tr("Sites may ask"), tr("Otherwise no new site can. Those you allowed go on."), noticeAsk, "notifications block all"),
      option(tr("Where they appear"), tr("In a corner of the screen, also while you use another program. A full screen is never disturbed: they come afterwards."), segments(tr("Where they appear"), [[false, tr("At the bottom")], [true, tr("At the top")]], s => s.notice_top, v => choose("notice_top", v)), "notifications corner position"),
      option(tr("Sound"), tr("The one you chose in Windows for notifications."), onOff(tr("Notification sound"), s => s.notice_sound, on => choose("notice_sound", on)), "notifications sound quiet"),
      option(tr("Show what they say"), tr("Otherwise only which site has something new."), onOff(tr("Show what they say"), s => s.notice_text, on => choose("notice_text", on)), "notifications privacy text"),
      option(tr("See how they look"), "", button(tr("Show one"), () => send("notice_try")), "notifications test try"),
      noticeRows];
  }],
  passwords: [tr("Passwords and forms"), "\uE72E", () => [
    option(tr("Offer to save passwords"), tr("Dust asks after you have signed in. Click the box on a site to choose a saved account."), onOff(tr("Offer to save passwords"), s => s.passwords, on => send("set_passwords", { on })), "login autofill sign in"),
    option(tr("Remember names, addresses and other form entries"), tr("The list that then opens below a box is drawn by the engine, not by Dust."), onOff(tr("Remember form entries"), s => s.autofill, on => send("set_autofill", { on })), "autofill"),
    option(tr("Saved form entries"), "", button(tr("Delete all"), () => send("forget_autofill")), "remove clear autofill"),
    option(tr("Saved passwords"), tr("Sealed with your Windows account and kept in this profile. Windows asks who you are before one is shown."), button(tr("Open passwords"), () => send("show_view", { name: "passwords" })), "list show import export csv checkup leaked passkeys generator"),
  ]],
  clear: [tr("Delete browsing data"), "\uE74D", () => {
    const what = { history: [tr("History"), tr("Also the tabs you closed, and the icons of visited sites."), true], cookies: [tr("Cookies and site data"), tr("Signs you out of most websites."), true], cache: [tr("Saved website files"), tr("Pages load a little slower the first time."), true],
      downloads: [tr("List of downloads"), tr("The files themselves stay."), false], rules: [tr("Site permissions"), tr("Everything you allowed or blocked, from all time."), false] };
    const since = pickOne(tr("Since when"), [[1, tr("The last hour")], [24, tr("The last 24 hours")], [168, tr("The last 7 days")], [672, tr("The last 4 weeks")], [0, tr("All time")]], () => {}, { id: "clear-hours" });
    const boxes = Object.entries(what).map(([name, [label, text, on]]) => { const box = toggle(label, on, () => {}); box.dataset.clear = name; return [name, box, option(label, text, box, "clear delete")]; });
    const go = button(tr("Delete"), () => send("clear_some", { what: { ...Object.fromEntries(boxes.map(([name, box]) => [name, box.checked])), hours: Number(since.value) } }), "primary");
    go.id = "clear-go";
    return [option(tr("From"), "", since, "time range clear"), ...boxes.map(b => b[2]), option(tr("Bookmarks, passwords and extensions stay."), "", go, "clear")];
  }],
  keys: [tr("Keyboard shortcuts"), "\uE765", () => [option(tr("Every shortcut can have other keys"), tr("Rest on a line and press the pencil. They belong to this profile."), null, "keyboard hotkeys keys change"), keysList()]],
  updates: [tr("Updates"), "\uE777", () => {
    const about = el("small", { role: "status" }), act = el("span", { className: "acts" }), news = el("div", { id: "update-news" }), back = el("div");
    const usual = { box: el("span"), was: null };
    const now = option(tr("Dust {0}", state.settings.version), "", act, "version update check new release"), how = list([["auto", tr("By itself")], ["tell", tr("Tell me first")], ["off", tr("Only when I ask")]], () => state.update.how, v => send("update", { do: "how", how: v }), "update-how");
    const channel = list([["stable", tr("Stable")], ["beta", tr("Beta")], ["nightly", tr("Nightly")]], () => state.update.channel, v => send("update", { do: "channel", channel: v }), "update-channel");
    now.querySelector(".words").append(about);
    let shown = "";
    follow(about, () => {
      const u = state.update, key = JSON.stringify(u);
      if (key === shown) return;
      shown = key;
      const { there } = u;
      about.textContent = !u.key ? tr("This copy was built without the key that proves a release is real, so it can't be updated from here yet.") : u.busy ? tr("Looking for a newer version\u2026")
        : there ? there.ready ? tr("Dust {0} was loaded and checked. It goes in when you close Dust.", there.version) : tr("Dust {0} is out.", there.version)
        : { newest: tr("This is the newest version."), none: tr("No version has been published yet."), wrong: tr("A newer version was found, but it isn't signed by Dust's maker or is damaged. It was not used."), unreachable: tr("The list of versions couldn't be reached. Nothing was changed.") }[u.said] ?? "";
      if (u.key && u.checked_at && !u.busy) about.textContent += " " + tr("Last look: {0}", ago(u.checked_at));
      const check = button(tr("Check now"), () => send("update", { do: "check" }));
      check.disabled = u.busy || !u.key;
      act.replaceChildren(...(there && !u.busy && u.installed ? [there.ready ? button(tr("Restart now"), () => send("update", { do: "install" }), "primary") : button(tr("Load it"), () => send("update", { do: "load" }), "primary")] : []), check);
      const text = there?.notes || u.notes;
      news.replaceChildren(...(text ? [el("h2", { textContent: tr("New in {0}", there?.notes ? there.version : state.settings.version) }), ...text.split("\n").filter(Boolean).map(line => el("p", { textContent: line.replace(/^[-*] /, "\u2022 ") }))] : []), ...(u.installed ? [] : [el("p", { textContent: tr("This copy wasn't put here by the installer, so it only tells you about newer versions.") })]));
      back.replaceChildren(...(u.before ? [option(tr("Go back to {0}", u.before), tr("The version from before the last update is still here. Your data stays."), button(tr("Go back"), () => send("update", { do: "back" })), "rollback previous earlier")] : []));
    });
    return [now, news,
      option(tr("New versions"), tr("Every version is checked against its maker's signature first, and must start here before it takes the place of this one. If it doesn't, this one stays."), how, "automatic manual auto update"),
      option(tr("Which versions"), tr("Beta gets new things earlier, and Nightly every step. Both can have mistakes."), channel, "stable beta nightly channel"), back,
      option(tr("Default browser"), tr("Links from other programs open in Dust. Windows asks you to choose this yourself."), follow(usual.box, () => {
        const d = state.update.default;
        if (usual.was === (usual.was = String(d))) return;
        usual.box.replaceChildren(d ? el("small", { textContent: tr("Dust is your default browser.") }) : button(tr("Choose Dust"), () => send("update", { do: "make_default" })));
      }), "default browser links windows")];
  }],
  about: [tr("About and reset"), "\uE946", () => [
    option(tr("Dust {0}", state.settings.version), tr("Uses Microsoft Edge WebView2 {0}.", state.settings.engine_version), null, "version update engine"),
    option(tr("Keyboard shortcuts"), "", button(tr("Change"), () => openSection("keys")), "keys"),
    option(tr("Extensions"), "", button(tr("Manage"), () => send("show_view", { name: "extensions" })), "addons plugins"),
    option(tr("Profiles"), "", button(tr("Manage"), () => send("show_view", { name: "profiles" })), "people accounts users"),
    option(tr("Reset settings"), tr("Your bookmarks, history, passwords, site permissions, colors and extensions stay."), button(tr("Reset"), () => send("reset_settings")), "default restore"),
  ]],
};
/** The sites that were allowed to send notifications, or not. */
let noticeRows = null, noticeAsk = null;
function showNotices({ blocked, sites }) {
  if (!noticeRows?.isConnected) return;
  noticeAsk.checked = !blocked.includes("Notifications");
  const decided = sites.filter(s => s.rules.Notifications).sort((a, b) => a.host.localeCompare(b.host));
  noticeRows.replaceChildren(el("h2", { textContent: tr("Sites") }), ...(decided.length ? decided.map(({ site, host, icon, rules }) => {
    const on = toggle(tr("Notifications from {0}", host), rules.Notifications.allow, e => change("site", { site, kind: "Notifications", allow: e.target.checked }));
    const drop = button("\uE711", () => change("site", { site, kind: "Notifications", allow: null }), "icon");
    drop.title = drop.ariaLabel = tr("Ask me again about {0}", host);
    const used = rules.Notifications.allow ? rules.Notifications.used ? tr("Last one {0}", ago(rules.Notifications.used)) : tr("Allowed") : tr("Blocked");
    const node = option(host, used, [on, drop], "notifications");
    node.classList.add("notice-site");
    node.prepend(pictureOf(icon));
    return node;
  }) : [el("p", { textContent: tr("No site has asked yet. When one does, you decide, and it is listed here.") })]));
}
const parts = [["look", "home", "search", "tabs", "focus", "downloads", "keys"], ["shield", "privacy", "sites", "notices", "passwords", "clear"], ["updates", "about"]];

/** What was stopped, and how the person's own rules were understood. */
function showFilters({ text, good, bad, totals }) {
  const box = $("own-filters"), stopped = $("stopped");
  if (box && document.activeElement !== box) box.value = text;
  if ($("own-said")) $("own-said").textContent = [good ? tr("Rules in use: {0}", good) : "", bad.length ? tr("Dust can't use line {0}.", bad.slice(0, 8).join(RTL ? "\u060c " : ", ")) : ""].filter(Boolean).join(" \u00b7 ");
  stopped?.replaceChildren(...[["Ads stopped", totals.ads], ["Trackers stopped", totals.trackers], ["Windows and visits stopped", totals.windows], ["Pages passed", totals.between]].map(([label, n]) => el("div", {}, el("span", { textContent: tr(label) }), el("b", { textContent: n.toLocaleString(LOCALE) }))),
    el("small", { textContent: tr("Since {0}", new Date(totals.since * 1000).toLocaleDateString(LOCALE, { dateStyle: "medium" })) }));
}

function settingsPage() {
  const find = el("input", { id: "settings-find", className: "box", type: "search", placeholder: tr("Search settings"), ariaLabel: tr("Search settings"), value: settingsWords, autocomplete: "off", spellcheck: false });
  find.oninput = () => { settingsWords = find.value; drawSection(); };
  const nav = el("nav", { className: "marks", ariaLabel: tr("Settings") }, find, ...parts.map(names => el("div", { className: "part" }, ...names.map(name => {
    const b = button("", () => openSection(name));
    b.dataset.section = name;
    b.append(el("span", { className: "icon", ariaHidden: "true", textContent: sections[name][1] }), el("span", { textContent: sections[name][0] }));
    return b;
  }))));
  return el("section", { className: "settings" }, nav, el("div", { id: "options" }));
}
function openSection(name, quiet) {
  settingsAt = name;
  settingsWords = "";
  if (!$("options")) return;
  $("settings-find").value = "";
  drawSection();
  $("view").scrollTop = 0;
  if (!quiet && byMouse()) play($("options"), [{ opacity: 0, transform: "translateY(5px)" }, { opacity: 1, transform: "none" }], 150);
}
function drawSection() {
  follows = [];
  const words = settingsWords.toLowerCase().split(/\s+/).filter(Boolean), node = $("options");
  const card = rows => el("div", { className: "card options" }, ...rows);
  for (const b of document.querySelectorAll("[data-section]")) b.ariaCurrent = !words.length && b.dataset.section === settingsAt ? "page" : null;
  if (!words.length) {
    const [title, , make] = sections[settingsAt], rows = make(), own = rows.find(r => r.id === "site-rules");
    node.replaceChildren(el("h1", { textContent: title }), card(rows.filter(r => r !== own)), ...(own ? [own] : []));
  } else {
    const found = Object.values(sections).flatMap(([title, , make]) => {
      const named = words.every(w => title.toLowerCase().includes(w));
      const rows = make().filter(r => r.dataset.words && (named || words.every(w => `${title} ${r.dataset.words}`.toLowerCase().includes(w))));
      return rows.length ? [el("h2", { textContent: title }), card(rows)] : [];
    });
    node.replaceChildren(el("h1", { textContent: tr("Search settings") }), ...(found.length ? found : [el("p", { textContent: tr("Nothing here is called \"{0}\". Try another word.", settingsWords) })]));
  }
  showRules();
}
const followSettings = () => follows.forEach(does => does(state.settings));

/** The rules of single sites, below those for all of them. */
function showRules(data) {
  if (data) rules = data;
  if (!rules) return;
  for (const pick of document.querySelectorAll("select[data-kind]")) pick.value = rules.blocked.includes(pick.dataset.kind) ? "block" : "ask";
  const own = $("site-rules");
  if (!own) return;
  const rows = rules.sites.map(({ site, host, icon: image, rules: kept }) => {
    const chips = Object.entries(kept).map(([kind, { allow }]) => {
      const [name] = rights[kind], b = button("", () => change("site", { site, kind, allow: null }), `rule ${allow ? "yes" : "no"}`);
      b.append(tr(allow ? "{0~}: allowed" : "{0~}: blocked", name), el("span", { className: "icon", ariaHidden: "true", textContent: "\uE711" }));
      b.title = b.ariaLabel = tr("Forget \"{0~}\" for {1}", name, host);
      return b;
    });
    return el("div", { className: "option" }, pictureOf(image), el("div", { className: "words" }, el("span", { textContent: host, title: site }), el("div", { className: "chips" }, ...chips)), button(tr("Remove"), () => change("forget", { site })));
  });
  own.replaceChildren(el("div", { className: "head" }, el("h2", { textContent: tr("Sites with their own permissions") }), ...(rows.length ? [button(tr("Forget all"), () => change("forget_all"))] : [])),
    rows.length ? el("div", { className: "card options" }, ...rows) : el("p", { textContent: tr("None yet. When you allow or block something for a site, it shows here. You can also click the lock in the address bar.") }));
}
