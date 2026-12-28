"use strict";
// The settings: sections on the left, one at a time, and a search that looks through all of them.
// The page is drawn once; after that every control only follows the state, so nothing jumps and the keyboard stays where it is.

// The sign of Dust, for its own pages.
const LOGO = "data:image/png;base64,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";
let settingsAt = "look", settingsWords = "", follows = [], rules = null;
const choose = (name, value) => send("choose", { choice: { [name]: value } });
const change = (name, value = null) => send("rules", { change: value === null ? name : { [name]: value } });
const follow = (node, does) => { follows.push(does); does(state.settings); return node; };

/** How much memory Dust takes at the moment, asked again while it can be seen. */
const memoryLine = () => {
  const node = option(tr("Memory now"), " ", button(tr("Free memory now"), () => { send("free_memory"); setTimeout(ask, 4000); }), "ram memory saver free"), says = node.querySelector("small");
  const ask = () => { if (node.isConnected && !document.hidden) send("memory"); };
  says.id = "memory-now";
  setTimeout(function again() { ask(); if (node.isConnected) setTimeout(again, 5000); });
  return node;
};
const showMemory = ({ used, closed, freed }) => {
  const says = $("memory-now");
  if (says) says.textContent = [tr("Dust uses {0} MB.", used), closed ? tr("Closed pages of sleeping tabs: {0}.", closed) : "", freed ? tr("They gave back about {0} MB.", freed) : ""].filter(Boolean).join(" ");
};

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
/** A list of fonts, which knows itself what is chosen. */
const marked = pick => follow(pick, () => pick.mark());
/** A switch that the engine only takes when it starts. Says so for as long as that is still to come. */
const nextStart = (name, control) => {
  const says = el("small", { className: "next-start", role: "status" });
  follow(says, s => { says.textContent = s.next_start[name] ? tr("Close Dust and open it again for this.") : ""; });
  return [says, control];
};
const minutesOf = n => n === 60 ? tr("1 hour") : n > 60 && n % 60 === 0 ? tr("{0} hours", n / 60) : tr("{0} minutes", n);
const levels = { Off: tr("Nothing is held back. Sites can follow you from one to the next."), Basic: tr("Holds back known trackers that other sites put in a page."), Balanced: tr("Also holds back those that a site uses itself. Most sites work as usual."), Strict: tr("Also holds back those that some sites need. A site may not work properly then.") };

const sections = {
  look: [tr("Appearance"), "\uE790", () => [
    option(tr("Language"), tr("The language of Dust, and of the pages it translates for you."), list([["", tr("Like Windows")], ["en", "English"], ["ar", "العربية"], ["es", "Español"]], s => s.language ?? "", v => choose("language", v || null), "language"), "language لغة اللغة idioma lengua english arabic spanish translate"),
    option(tr("Theme"), tr("Private windows are always dark."), segments(tr("Theme"), [["System", tr("Windows")], ["Light", tr("Light")], ["Dark", tr("Dark")]], s => s.theme, theme => send("set_theme", { theme })), "dark mode night light color"),
    option(tr("Themes"), tr("One click changes the colors, the background, the corners and the letters."), themeGallery(does => { follows.push(does); does(); }), "midnight ocean dunes aurora rose forest ember lavender mint graphite paper color background wallpaper"),
    option(tr("Moving background"), tr("The picture or the dust behind the homepage drifts slowly. It rests while another window is in front, and while Dust asks little of this computer."), onOff(tr("Moving background"), () => state.look.moving, on => setLook(l => { l.moving = on; })), "animation animated live wallpaper motion still background خلفية متحركة fondo animado"),
    option(tr("Smooth scrolling"), tr("Off, pages and the row of tabs move in one step. The tabs follow at once, websites when Dust was closed and opened again."), onOff(tr("Smooth scrolling"), s => s.smooth, on => choose("smooth_scroll", on)), "scroll animation motion glide wheel disable"),
    option(tr("Font of Dust"), tr("Menus, tabs and Dust's own pages."), marked(dustFonts(tr("Font of Dust"))), "font letters typeface text"),
    option(tr("Font of websites"), tr("Every website in one font. Signs and code keep their own. Counts from the next page on."), marked(siteFonts(tr("Font of websites"))), "font letters typeface text reading"),
    option(tr("Dark websites"), tr("Darkens websites that have no dark look of their own, while Dust is dark. Pictures stay as they are."), onOff(tr("Dark websites"), s => s.dark_sites, on => choose("dark_sites", on)), "dark mode force night"),
    option(tr("Shape of the window"), "", segments(tr("Shape of the window"), FRAMES, () => state.look.style.frame, v => setLook(l => { l.style.frame = v; })), "frame border card float full"),
    option(tr("Shape of the tabs"), "", segments(tr("Shape of the tabs"), TAB_SHAPES, () => state.look.style.tabs, v => setLook(l => { l.style.tabs = v; })), "pill joined line"),
    option(tr("Tabs at the side"), tr("One below the other, with room for their names. Good for many tabs and wide screens."), onOff(tr("Tabs at the side"), () => state.look.side_tabs, on => setLook(l => { l.side_tabs = on; })), "vertical tabs sidebar"),
    option(tr("Size of pages"), tr("Every page starts at this size. The menu still changes one page."), list([50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300].map(n => [n, `${n}%`]), s => s.zoom, v => choose("zoom", Number(v)), "zoom"), "zoom text larger smaller font"),
    option(tr("Bookmarks bar"), tr("A row with your bookmarks below the toolbar."), onOff(tr("Bookmarks bar"), () => state.look.bookmarks_bar, on => setLook(l => { l.bookmarks_bar = on; })), "favorites"),
    option(tr("Full address"), tr("Shows the whole address of a page. Otherwise only the name of its site."), onOff(tr("Full address"), () => state.look.full_address, on => setLook(l => { l.full_address = on; })), "url link path address bar العنوان الرابط dirección"),
    option(tr("Colors, letters and toolbar"), tr("Choose colors, corners, a picture, and which buttons you see."), button(tr("Customize"), () => openPanel("customize")), "theme font background wallpaper buttons customize"),
  ]],
  home: [tr("Homepage and startup"), "\uE80F", () => [
    option(tr("Reopen the tabs from last time"), tr("Otherwise Dust starts with the homepage."), onOff(tr("Reopen the tabs from last time"), s => s.restore, on => send("set_restore", { on })), "startup session continue restore"),
    option(tr("Open at once"), tr("Dust stays ready for an hour after its last window, and the profile you used last gets ready behind this one. Sites that forget you when the browser closes do so after that."), onOff(tr("Open at once"), s => s.stay_ready, on => choose("stay_ready", on)), "startup fast speed quick background"),
    option(tr("Get ready with Windows"), tr("Dust starts without a window when you sign in, so that the first one opens at once too. It takes a little memory all the time."), onOff(tr("Get ready with Windows"), s => s.with_windows, on => send("with_windows", { on })), "startup boost sign in autostart fast speed"),
    option(tr("Frequently visited sites"), tr("Shown on the homepage, never in private windows."), onOff(tr("Frequently visited sites"), s => s.frequent, on => send("set_frequent", { on })), "top sites new tab"),
    option(tr("Bookmarks on the homepage"), "", onOff(tr("Bookmarks on the homepage"), () => state.look.home_bookmarks, on => setLook(l => { l.home_bookmarks = on; })), "favorites new tab"),
    option(tr("Clock"), "", onOff(tr("Clock"), () => state.look.clock, on => setLook(l => { l.clock = on; })), "time date new tab"),
  ]],
  bring: [tr("Other browsers"), "\uE77B", () => { setTimeout(send, 0, "bring_look"); return [el("div", { id: "bring" })]; }],
  search: [tr("Search"), "\uE721", () => [
    option(tr("Search engine"), tr("Used by the address bar and the homepage."), list(state.settings.engines.map(n => [n, n]), s => s.engine, name => send("set_search", { name }), "engine"), "google bing duckduckgo brave default"),
    option(tr("In private windows"), tr("Google often asks new private windows to prove they aren't a robot. Another engine rarely does."), list([["", tr("The same engine")], ...state.settings.engines.map(n => [n, n])], s => s.private_engine ?? "", name => send("set_private_search", { name: name || null }), "private-engine"), "incognito robot captcha engine"),
    option(tr("Suggest searches while I type"), tr("What you type goes to your search engine without cookies. Addresses, mail addresses and long numbers are not sent, and private windows send nothing. Brave Search gives none."), onOff(tr("Suggest searches while I type"), s => s.live, on => send("set_live_search", { on })), "autocomplete suggestions live"),
  ]],
  ai: [tr("AI"), "\uE8BD", () => aiSettings()],
  tabs: [tr("Tabs and memory"), "\uE7C4", () => {
    const after = list([5, 15, 30, 60, 120, 360].map(n => [n, minutesOf(n)]), s => s.sleep_after, v => choose("sleep_after", Number(v)), "sleep-after");
    follow(after, s => { after.disabled = !s.sleep; });
    return [
      option(tr("How much Dust uses of this computer"), tr("Dust measures how smoothly this computer draws, and moves more, less or not at all by that. On weak computers it also keeps less in memory and puts tabs to sleep sooner. Cardboard asks websites for less movement too, from the next start."), list([["Fitting", tr("Fits this computer")], ["Bare", tr("Cardboard, for the oldest computers")], ["Light", tr("As little as possible")], ["Full", tr("All it needs to be fastest")]], s => s.power, v => choose("power", v), "power"), "performance slow old weak battery ram cpu light fast"),
      memoryLine(),
      option(tr("Task manager"), tr("What each tab takes, and a way to end one that hangs. Shift+Esc opens it too."), button(tr("Open"), () => openPanel("tasks")), "processes cpu memory end hang"),
      option(tr("Use the graphics card"), tr("Makes pages and videos smooth. Turn it off only if you see flicker, black areas or wrong colors."), nextStart("graphics", onOff(tr("Use the graphics card"), s => s.graphics, on => choose("graphics", on))), "hardware acceleration gpu flicker black screen"),
      option(tr("Put unused tabs to sleep"), tr("Saves memory and battery. Pinned tabs, and tabs with sound or a download, stay awake."), onOff(tr("Put unused tabs to sleep"), s => s.sleep, on => send("set_sleep", { on })), "memory performance battery ram saver"),
      option(tr("Sleep after"), tr("Counted from when you last saw the tab. A page that sleeps for half an hour is closed if nothing would be lost, sooner when memory is short. It loads again where you were, with its way back."), after, "memory performance minutes"),
      option(tr("Videos on YouTube"), tr("The format that your graphics card plays by itself keeps the computer cool. On older cards the sharpest is then 1080p. Counts from the next page on."), list([["Fitting", tr("Fits this computer")], ["Light", tr("Always the lightest")], ["All", tr("As YouTube likes")]], s => s.films, v => choose("films", v), "films"), "lighter 4k 1440p h264 vp9 av1 codec performance cpu gpu battery video"),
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
      option(tr("Ask sites not to sell my data"), tr("Dust says so to every website you visit (Global Privacy Control). In some countries and states they must obey."), onOff(tr("Ask sites not to sell my data"), s => s.ask_privacy, on => choose("ask_privacy", on)), "gpc global privacy control do not track dnt sell share"),
      option(tr("Block cookies of other sites"), tr("Sites inside a page, such as advertisers, can't recognize you by cookies. Some sign-ins and embedded players stop working."), nextStart("foreign_cookies", onOff(tr("Block cookies of other sites"), s => !s.foreign_cookies, on => choose("foreign_cookies", !on))), "third-party cookies"),
      option(tr("Dangerous sites and files"), tr("Always on. The engine checks them with Microsoft SmartScreen, which receives the addresses it checks."), null, "malware phishing safe browsing smartscreen"),
      option(tr("What sites may do"), tr("Camera, location, notifications, sound and more."), button(tr("Site permissions"), () => openSection("sites"))),
      option(tr("Report Dust's problems"), tr("When Dust stops, freezes or starts slowly, its maker is told what kind of problem it was, where in Dust's code, and the versions of Dust, the engine and Windows. Never sites, names, files or anything you typed."), onOff(tr("Report Dust's problems"), () => state.update.problems, on => send("update", { do: "problems", on })), "crash freeze slow error report telemetry diagnostics"),
      option(tr("What Dust remembers"), tr("History, cookies and files."), button(tr("Delete browsing data"), () => openSection("clear")), "clear")];
  }],
  shield: [tr("Ads and unwanted pages"), "\uF140", () => {
    const made = el("small"), update = button(tr("Update now"), () => { update.disabled = true; send("shield_update"); }), free = el("div", { id: "ads-on" });
    const lists = option(tr("Lists"), "", update, "easylist filters update");
    lists.querySelector(".words").append(follow(made, s => { update.disabled = s.shield_busy || !s.block_ads && s.tracking === "Off"; made.textContent = s.shield_busy ? tr("Fetching the newest lists") : s.shield_at ? tr("EasyList, EasyPrivacy, Liste AR, uBlock and a list of betting sites. Updated {0}.", ago(s.shield_at)) : tr("They couldn't be fetched yet. Dust tries again at the next start."); }));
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
      option(tr("Block ads"), tr("Pages load faster and use less memory. The lock in the address bar shows what was stopped, and lets one site show everything."), onOff(tr("Block ads"), s => s.block_ads, on => choose("block_ads", on)), "adblock advertisement banner tracker"),
      option(tr("Stop pages from sending you elsewhere"), tr("Part of the same switch. A click on a player opens nothing but the video. Betting sites and advertisers never open by themselves, and Dust asks before it opens a window you may not have wanted."), null, "popup popunder redirect betting gambling casino video"),
      el("div", { id: "stopped", className: "facts" }),
      option(tr("Close windows in doubt at once"), tr("Dust asks about a window that you may not have wanted. With this it closes it without asking."), onOff(tr("Close windows in doubt at once"), s => s.ads_level > 1, on => choose("ads_level", on ? 2 : 1)), "protection level strict popup"),
      option(tr("Tracking prevention"), tr("How much is held back from those who follow you from site to site."), button(tr("Privacy"), () => openSection("privacy")), "trackers level basic balanced strict"),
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
    const sweep = (name, label) => onOff(label, s => s.on_close[name], on => choose("on_close", { ...state.settings.on_close, [name]: on }));
    const atEnd = [["history", tr("History"), tr("Also the list of downloads and the tabs you closed. Tabs that Dust opens again next time stay.")], ["cookies", tr("Cookies and site data"), tr("Signs you out of most websites.")], ["cache", tr("Saved website files"), tr("Pages load a little slower the first time.")]]
      .map(([name, label, text]) => option(label, text, sweep(name, tr("{0}: delete when the last window is closed", label)), "clear on exit close delete automatically"));
    const closing = [el("h2", { textContent: tr("When the last window is closed") }), ...atEnd];
    return [option(tr("From"), "", since, "time range clear"), ...boxes.map(b => b[2]), option(tr("Bookmarks, passwords and extensions stay."), "", go, "clear"), ...closing];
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
      option(tr("What's new"), tr("A page on Dust's website shows what this version brought. It opens by itself once after an update."), button(tr("Open"), () => send("update", { do: "news" })), "news changes features release notes"),
      option(tr("New versions"), tr("Every version is checked against its maker's signature first, and must start here before it takes the place of this one. If it doesn't, this one stays."), how, "automatic manual auto update"),
      option(tr("Which versions"), tr("Beta gets new things earlier, and Nightly every step. Both can have mistakes."), channel, "stable beta nightly channel"), back,
      option(tr("Count my updates"), tr("Adds one to a number on Dust's website after an update. It says only that a Windows computer has a new version, never which one or whose."), onOff(tr("Count my updates"), () => state.update.count, on => send("update", { do: "count", on })), "metrics statistics anonymous privacy telemetry"),
      option(tr("Default browser"), tr("Links from other programs open in Dust. Windows asks you to choose this yourself."), follow(usual.box, () => {
        const d = state.update.default;
        if (usual.was === (usual.was = String(d))) return;
        usual.box.replaceChildren(d ? el("small", { textContent: tr("Dust is your default browser.") }) : button(tr("Choose Dust"), () => send("update", { do: "make_default" })));
      }), "default browser links windows")];
  }],
  about: [tr("About and reset"), "\uE946", () => [
    option(tr("Dust {0}", state.settings.version), tr("Engine {0}", state.settings.engine_version), null, "version update engine"),
    option(tr("Help on the web"), tr("Guides, answers, and a page to report a problem."), [button(tr("Help"), () => send("update", { do: "help" })), button(tr("Report a problem"), () => send("update", { do: "report" }))], "support contact bug website"),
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
  }) : [nothing("\uEA8F", tr("No site has asked yet. When one does, you decide, and it is listed here."))]));
}
const parts = [["look", "home", "bring", "search", "ai", "tabs", "focus", "downloads", "keys"], ["shield", "privacy", "sites", "notices", "passwords", "clear"], ["updates", "about"]];

const openBringing = () => { settingsAt = "bring"; send("shortcut", { name: "settings" }); };
/** What was chosen stays while the lists are drawn again. */
const bringing = { out: new Set(), apart: true, bookmarks: true, visits: true, tabs: true, leave_out: "" };
const counted = ({ bookmarks, visits, tabs, groups }) => [bookmarks ? tr("Bookmarks: {0}", bookmarks.toLocaleString(LOCALE)) : "", visits ? tr("Visits: {0}", visits.toLocaleString(LOCALE)) : "", tabs ? tr("Open tabs: {0}", tabs) : "", groups ? tr("Tab groups: {0}", groups) : ""].filter(Boolean).join(" \u00b7 ");
function showBringing({ can, sources, busy, done, batches }) {
  const box = $("bring");
  if (!box) return;
  if (!can) return box.replaceChildren(nothing("\uE77B", tr("A guest leaves nothing behind. Open a profile to bring something in.")));
  const card = (...rows) => el("div", { className: "bring-rows" }, ...rows), title = text => el("h2", { textContent: text });
  const go = button(tr("Bring in"), () => send("bring", { pick: chosen(), apart: bringing.apart, bookmarks: bringing.bookmarks, visits: bringing.visits, tabs: bringing.tabs, leave_out: bringing.leave_out }), "primary");
  go.id = "bring-go";
  const chosen = () => (sources ?? []).map((_, i) => i).filter(i => !bringing.out.has(`${sources[i].browser}/${sources[i].profile}/${i}`));
  const settle = () => { go.disabled = busy || !chosen().length || !(bringing.bookmarks || bringing.visits || bringing.tabs); };
  const rows = (sources ?? []).map((s, i) => {
    const key = `${s.browser}/${s.profile}/${i}`, name = `${s.browser} \u00b7 ${s.profile}`;
    const node = option(name, [counted(s), s.held ? tr("Close it to bring in its open tabs too.") : ""].filter(Boolean).join(" \u00b7 "), toggle(name, !bringing.out.has(key), e => { bringing.out[e.target.checked ? "delete" : "add"](key); settle(); }));
    node.classList.add("bring-from");
    node.prepend(el("span", { className: "letter", ariaHidden: "true", textContent: [...s.browser][0].toUpperCase() }));
    return node;
  });
  const pick = (name, label, text) => option(label, text, toggle(label, bringing[name], e => { bringing[name] = e.target.checked; settle(); }));
  const how = segmented(tr("Where it goes"), [[true, tr("A profile for each")], [false, tr("All into this one")]], v => { bringing.apart = v === true || v === "true"; how.mark(bringing.apart); });
  how.mark(bringing.apart);
  const leave = el("input", { id: "bring-leave", className: "box", dir: "ltr", autocomplete: "off", spellcheck: false, placeholder: "example.com, example.org", ariaLabel: tr("Leave out these websites"), value: bringing.leave_out, oninput: e => { bringing.leave_out = e.target.value; } });
  const wait = busy ? [el("p", { role: "status", textContent: sources ? tr("Bringing it in\u2026") : tr("Looking for other browsers\u2026") })] : [];
  const told = done.map(d => el("p", { role: "status", className: "bring-done", dir: "auto", textContent: `${d.from}${d.to ? ` \u2192 ${d.to}` : ""}: ` + (d.open ? tr("This profile is open. Close its windows, then try again.")
    : (counted(d.batch) || tr("Nothing new.")) + (d.batch.already ? ` \u00b7 ${tr("Already here: {0}", d.batch.already)}` : "")) }));
  settle();
  box.replaceChildren(...wait, ...told,
    ...(rows.length ? [el("div", { className: "bring-head" }, title(tr("Found on this computer")), button(tr("Look again"), () => send("bring_look"))), card(...rows), title(tr("What to bring in")), card(
      pick("bookmarks", tr("Bookmarks"), tr("With their folders. Those you have already don't come twice.")),
      pick("visits", tr("History"), tr("Dust remembers up to 10,000 visits. Its own always stay.")),
      pick("tabs", tr("Open tabs"), tr("They come as saved tab groups and load only when you open them.")),
      option(tr("Leave out these websites"), tr("Nothing of theirs is brought in."), leave),
      option(tr("Where it goes"), "", how)), el("div", { className: "actions" }, go)] : sources && !busy ? [nothing("\uE77B", tr("No other browser with something to bring in was found."))] : []),
    title(tr("By file")), card(
      option(tr("Bookmarks from a file"), tr("Every browser can export its bookmarks as an HTML file."), button(tr("Choose file"), () => send("bring_file"))),
      option(tr("Passwords"), tr("Browsers seal them for themselves, and Dust doesn't break that. Export them in the settings of the other browser as a CSV file, choose it here, and delete it afterwards."), button(tr("Choose file"), () => send("passwords_import")))),
    ...(batches.length ? [title(tr("Brought into this profile")), card(...batches.map(b => option(b.from, `${new Date(b.at * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" })} \u00b7 ${counted(b)}`, button(tr("Take out again"), () => send("bring_undo", { at: b.at, from: b.from })))))] : []),
    el("p", { textContent: tr("Dust only reads the files of other browsers. Cookies stay there, so you sign in to websites once more.") }));
}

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
  const nav = el("nav", { className: "marks", ariaLabel: tr("Settings") }, ...parts.map(names => el("div", { className: "part" }, ...names.map(name => {
    const b = button("", () => openSection(name));
    b.dataset.section = name;
    b.append(el("span", { className: "icon", ariaHidden: "true", textContent: sections[name][1] }), el("span", { textContent: sections[name][0] }));
    return b;
  }))));
  return wholePage("options-page", tr("Settings"), nav, el("div", { id: "options" }), find);
}
function openSection(name, quiet) {
  if (name === "updates") send("update", { do: "visit" });
  settingsAt = name;
  settingsWords = "";
  if (!$("options")) return;
  $("settings-find").value = "";
  drawSection();
  toTop();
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
    node.replaceChildren(el("h1", { textContent: tr("Search settings") }), ...(found.length ? found : [nothing("\uE721", tr("Nothing here is called \"{0}\". Try another word.", settingsWords))]));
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
    rows.length ? el("div", { className: "card options" }, ...rows) : nothing("\uE72E", tr("None yet. When you allow or block something for a site, it shows here. You can also click the lock in the address bar.")));
}

// From the last file: what comes now may be drawn with parts of any of them.
send("ready");
