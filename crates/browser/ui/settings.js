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
