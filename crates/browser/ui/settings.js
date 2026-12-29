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
    option(tr("Tab layout"), tr("In a row at the top, or one below the other at a side, with room for their names."), segments(tr("Tab layout"), [["top", tr("Horizontal")], ["left", tr("Left")], ["right", tr("Right")]], tabLayout, setTabLayout), "vertical tabs sidebar side horizontal"),
    option(tr("Side tabs as icons"), tr("They open while the pointer is on them."), onOff(tr("Side tabs as icons"), () => state.look.tabs_narrow, on => setLook(l => { l.tabs_narrow = on; })), "vertical tabs collapse narrow hover"),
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
  bring: [tr("Other browsers"), "\uE774", () => { setTimeout(send, 0, "bring_look"); return [el("div", { id: "bring" })]; }],
  search: [tr("Search"), "\uE721", () => [
    option(tr("Search engine"), tr("Used by the address bar and the homepage. Results come in the language of Dust."), list(state.settings.engines.map(n => [n, n]), s => s.engine, name => send("set_search", { name }), "engine"), "google bing duckduckgo brave default"),
    option(tr("In private windows"), tr("Google often asks new private windows to prove they aren't a robot. Another engine rarely does."), list([["", tr("The same engine")], ...state.settings.engines.map(n => [n, n])], s => s.private_engine ?? "", name => send("set_private_search", { name: name || null }), "private-engine"), "incognito robot captcha engine"),
    option(tr("Suggest searches while I type"), tr("What you type goes to your search engine without cookies. Addresses, mail addresses and long numbers are not sent, and private windows send nothing. Brave Search gives none."), onOff(tr("Suggest searches while I type"), s => s.live, on => send("set_live_search", { on })), "autocomplete suggestions live"),
  ]],
  account: [tr("Account"), "\uE77B", () => accountSettings()],
  ai: [tr("AI"), "\uF4A5", () => aiSettings()],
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
      option(tr("Undo messages against blockers"), tr("Part of the same switch. Some sites cover the page, empty it or say that your session ended when they notice that ads are stopped. Dust brings the page back. Messages that ask you to pay or sign in stay."), null, "anti adblock detected wall session ended expired disable blocker"),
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
      option(tr("Sound"), tr("For every site that has none of its own below. Choosing one plays it."), [tunePick(tr("Sound of notifications"), "", s => s.notice_tune || "Windows", v => choose("notice_tune", v)), onOff(tr("Notification sound"), s => s.notice_sound, on => choose("notice_sound", on))], "notifications sound quiet"),
      option(tr("Notifications of Windows"), tr("While you use another program, Windows shows them, and its notification centre keeps them until you have seen them."), onOff(tr("Notifications of Windows"), s => s.notice_windows, on => choose("notice_windows", on)), "windows toast action center message whatsapp instagram"),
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
  feedback: [tr("Rate Dust"), "\uE734", () => feedbackSettings()],
  about: [tr("About and reset"), "\uE946", () => [
    option(tr("Dust {0}", state.settings.version), tr("Engine {0}", state.settings.engine_version), null, "version update engine"),
    option(tr("Help on the web"), tr("Guides, answers, and a page to report a problem."), [button(tr("Help"), () => send("update", { do: "help" })), button(tr("Report a problem"), () => send("update", { do: "report" }))], "support contact bug website"),
    option(tr("Keyboard shortcuts"), "", button(tr("Change"), () => openSection("keys")), "keys"),
    option(tr("Extensions"), "", button(tr("Manage"), () => send("show_view", { name: "extensions" })), "addons plugins"),
    option(tr("Profiles"), "", button(tr("Manage"), () => send("show_view", { name: "profiles" })), "people accounts users"),
    option(tr("Reset settings"), tr("Your bookmarks, history, passwords, site permissions, colors and extensions stay."), button(tr("Reset"), () => send("reset_settings")), "default restore"),
  ]],
};
/** Which sound, and a button to hear it. Without `usual` there is no "same as all". */
const TUNE_NAMES = { Drop: tr("Drop"), Chime: tr("Chime"), Bell: tr("Bell"), Marimba: tr("Marimba"), Bubble: tr("Bubble"), Harp: tr("Harp"), Glass: tr("Glass"), Knock: tr("Knock"), Bird: tr("Bird"), Pulse: tr("Pulse"), Echo: tr("Echo"), Sunrise: tr("Sunrise") };
function tunePick(label, usual, read, change) {
  const pick = pickOne(label, [...(usual ? [["", usual]] : []), ["Windows", tr("As in Windows")], ...state.settings.tunes.map(t => [t, TUNE_NAMES[t]]), ["None", tr("No sound")]], v => { change(v); send("notice_hear", { tune: v }); });
  const hear = button("\uE768", () => send("notice_hear", { tune: pick.value }), "icon");
  hear.title = hear.ariaLabel = tr("Play this sound");
  return follow(el("span", { className: "tune" }, hear, pick), s => { pick.value = read(s); hear.disabled = pick.value === "None"; });
}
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
    const tune = tunePick(tr("Sound of {0}", host), tr("Same as all"), () => rules.Notifications.sound ?? "", v => change("tune", { site, tune: v }));
    tune.hidden = !rules.Notifications.allow;
    const node = option(host, used, [tune, on, drop], "notifications");
    node.classList.add("notice-site");
    node.prepend(pictureOf(icon));
    return node;
  }) : [nothing("\uEA8F", tr("No site has asked yet. When one does, you decide, and it is listed here."))]));
}
const parts = [["account", "look", "home", "bring", "search", "ai", "tabs", "focus", "downloads", "keys"], ["shield", "privacy", "sites", "notices", "passwords", "clear"], ["updates", "feedback", "about"]];

const accountAsk = (what, more = {}) => send("account", { ask: { do: what, ...more } });
function accountSettings() {
  const only = (node, when) => follow(node, s => { node.hidden = !when(s.account); });
  const who = option(tr("Your account"), "", button(tr("Disconnect"), () => accountAsk("disconnect")), "sign out log out"), whoWords = el("small", { dir: "auto" });
  who.querySelector(".words").append(follow(whoWords, s => { whoWords.textContent = s.account.email || tr("Connected"); }));
  const keep = option(tr("Keep my settings in the account"), "", onOff(tr("Keep my settings in the account"), s => s.account.keeps, on => accountAsk("keep", { on })), "sync backup restore cloud"), keepWords = el("small", { role: "status" });
  keep.querySelector(".words").append(follow(keepWords, s => {
    const a = s.account, at = a.saved_at ? new Date(a.saved_at * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" }) : "";
    keepWords.textContent = a.said === "deleted" ? tr("The copy was deleted on the website, so this is off now.") : !a.keeps ? tr("Off. Nothing is sent.") : a.said === "offline" ? tr("The website can't be reached. Dust tries again by itself.") : a.said === "large" ? tr("This is more than the account can hold.") : at ? tr("Saved {0}", at) : tr("Saving\u2026");
  }));
  const gone = el("p", { role: "status" });
  follow(gone, s => { gone.hidden = s.account.said !== "key"; gone.textContent = tr("Your account no longer knows this Dust. Connect it again."); });
  return [only(el("p", { textContent: tr("A guest leaves nothing behind. Open a profile to connect an account.") }), a => !a.can),
    only(option(tr("Keep your settings with a free account"), tr("Theme, settings, bookmarks and homepage come back on a new computer or after installing Dust again."), button(tr("Connect"), () => accountAsk("connect"), "primary"), "sign in log in register sync"), a => a.can && !a.connected),
    only(who, a => a.connected), only(keep, a => a.connected),
    only(option(tr("What is kept"), tr("Theme, settings, background, bookmarks, homepage, keyboard shortcuts and your skills. The website encrypts them and holds the key to that. Passwords, history, extensions and open tabs stay here."), null, "privacy"), a => a.can),
    only(option(tr("On the website"), tr("Delete the copy or the account there."), button(tr("Open"), () => openSite(`${state.settings.assistant.site}/account`))), a => a.connected),
    gone];
}

// What someone thinks of Dust

const rating = { stars: 0, text: "", said: "" };
let drawRating = () => {};
const rateStars = (read, pick) => {
  const stars = [1, 2, 3, 4, 5].map(n => {
    const b = button("\uE734", () => pick(n), "icon star");
    b.title = b.ariaLabel = tr("{0} of 5 stars", n);
    b.onpointerenter = () => mark(n); b.onpointerleave = () => mark(read());
    return b;
  }), mark = n => stars.forEach((b, i) => { b.textContent = i < n ? "\uE735" : "\uE734"; b.classList.toggle("on", i < n); b.ariaPressed = String(i + 1 === read()); });
  mark(read());
  stars.mark = () => mark(read());
  return stars;
};
const openFeedback = () => { rating.said = ""; send("show_view", { name: "settings" }); settingsAt = "feedback"; if (state.view === "settings") openSection("feedback"); };
function rated(ok) { rating.said = ok ? "ok" : "no"; if (ok) { rating.stars = 0; rating.text = ""; } drawRating(); }
function feedbackSettings() {
  const stars = rateStars(() => rating.stars, n => { rating.stars = n; rating.said = ""; draw(); });
  const text = el("textarea", { className: "box", rows: 4, maxLength: 2000, dir: "auto", placeholder: tr("What do you like, and what is missing?"), ariaLabel: tr("What do you like, and what is missing?"), value: rating.text, oninput: () => { rating.text = text.value; } });
  const says = el("small", { role: "status" }), go = button(tr("Send"), () => { rating.said = "wait"; draw(); accountAsk("rate", { stars: rating.stars, text: rating.text }); }, "primary");
  const draw = drawRating = () => {
    stars.mark();
    if (rating.said === "ok") text.value = "";
    go.disabled = !rating.stars || rating.said === "wait";
    says.textContent = { ok: tr("Thank you. It was sent."), no: tr("It couldn't be sent. Try again in a moment."), wait: tr("Sending\u2026") }[rating.said] ?? tr("Only the stars, your words, the version and the language are sent.");
  };
  draw();
  const form = el("div", { id: "feedback", className: "option" }, el("div", { className: "words" }, el("span", { textContent: tr("How do you like Dust?") })), el("div", { className: "stars", role: "group", ariaLabel: tr("Stars") }, ...stars), text, el("div", { className: "actions" }, says, go));
  form.dataset.words = "feedback rating review stars opinion suggestion";
  return [form, option(tr("Report a problem"), tr("Something doesn't work? The page on the website asks what we need to know."), button(tr("Open"), () => send("update", { do: "report" })), "bug support")];
}

const openBringing = () => { send("show_view", { name: "settings" }); settingsAt = "bring"; if (state.view === "settings") openSection("bring"); };
/** What was chosen stays while the lists are drawn again. */
const bringing = { out: new Set(), apart: true, bookmarks: true, visits: true, tabs: true, settings: true, addresses: true, extensions: true, leave_out: "" };
const counted = ({ bookmarks, visits, tabs, groups, settings, addresses, extensions }) => [bookmarks ? tr("Bookmarks: {0}", bookmarks.toLocaleString(LOCALE)) : "", visits ? tr("Visits: {0}", visits.toLocaleString(LOCALE)) : "", tabs ? tr("Open tabs: {0}", tabs) : "", groups ? tr("Tab groups: {0}", groups) : "", settings ? tr("Settings: {0}", settings) : "", addresses ? tr("Addresses: {0}", addresses) : "", extensions ? tr("Extensions: {0}", extensions) : ""].filter(Boolean).join(" \u00b7 ");
function showBringing({ can, sources, busy, done, batches }) {
  const box = $("bring");
  if (!box) return;
  if (!can) return box.replaceChildren(nothing("\uE77B", tr("A guest leaves nothing behind. Open a profile to bring something in.")));
  const card = (...rows) => el("div", { className: "bring-rows" }, ...rows), title = text => el("h2", { textContent: text });
  const go = button(tr("Bring in"), () => send("bring", { pick: chosen(), apart: bringing.apart, bookmarks: bringing.bookmarks, visits: bringing.visits, tabs: bringing.tabs, settings: bringing.settings, addresses: bringing.addresses, extensions: bringing.extensions, leave_out: bringing.leave_out }), "primary");
  go.id = "bring-go";
  const chosen = () => (sources ?? []).map((_, i) => i).filter(i => !bringing.out.has(`${sources[i].browser}/${sources[i].profile}/${i}`));
  const settle = () => { go.disabled = busy || !chosen().length || !(bringing.bookmarks || bringing.visits || bringing.tabs || bringing.settings || bringing.addresses || bringing.extensions); };
  const rows = (sources ?? []).map((s, i) => {
    const key = `${s.browser}/${s.profile}/${i}`, name = `${s.browser} \u00b7 ${s.profile}`;
    const passwords = button(tr("Import passwords"), () => send("bring_passwords", { source: i, apart: bringing.apart, leave_out: bringing.leave_out }));
    passwords.ariaLabel = tr("Import passwords for {0}", name);
    passwords.disabled = busy;
    const node = option(name, [counted(s), s.passwords ? tr("Passwords can be exported from this browser.") : "", s.held ? tr("Close it to bring in its open tabs too.") : ""].filter(Boolean).join(" \u00b7 "), el("div", { className: "actions" }, passwords, toggle(name, !bringing.out.has(key), e => { bringing.out[e.target.checked ? "delete" : "add"](key); settle(); })));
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
    : (counted(d.batch) || tr("Nothing new.")) + (d.batch.already ? ` \u00b7 ${tr("Already here: {0}", d.batch.already)}` : "") + (d.batch.skipped ? ` \u00b7 ${tr("Skipped or already saved: {0}", d.batch.skipped)}` : "") + (d.batch.warnings?.length ? ` \u00b7 ${d.batch.warnings.join(" ")}` : "")) }));
  settle();
  box.replaceChildren(...wait, ...told,
    ...(rows.length ? [el("div", { className: "bring-head" }, title(tr("Found on this computer")), button(tr("Look again"), () => send("bring_look"))), card(...rows), title(tr("What to bring in")), card(
      pick("bookmarks", tr("Bookmarks"), tr("With their folders. Those you have already don't come twice.")),
      pick("visits", tr("History"), tr("Dust remembers up to 10,000 visits. Its own always stay.")),
      pick("tabs", tr("Open tabs"), tr("They come as saved tab groups and load only when you open them.")),
      pick("settings", tr("Browser settings"), tr("Theme, search engine, startup behavior, zoom and bookmarks bar. Your existing custom choices stay.")),
      pick("addresses", tr("Saved addresses"), tr("Contact details, encrypted in this profile. Enable Remember form entries to use them.")),
      pick("extensions", tr("Extensions"), tr("Compatible packages are copied without account data. Review permissions before first use.")),
      option(tr("Leave out these websites"), tr("Nothing of theirs is brought in."), leave),
      option(tr("Where it goes"), "", how)), el("p", { textContent: tr("Export passwords as CSV in your other browser, then use Import passwords beside its profile. Where it goes and excluded websites apply to passwords too. Existing passwords stay unchanged.") }), el("div", { className: "actions" }, go)] : sources && !busy ? [nothing("\uE77B", tr("No other browser with something to bring in was found."))] : []),
    title(tr("By file")), card(
      option(tr("Bookmarks from a file"), tr("Every browser can export its bookmarks as an HTML file."), button(tr("Choose file"), () => send("bring_file"))),
      option(tr("Passwords"), tr("Browsers seal them for themselves, and Dust doesn't break that. Export them in the settings of the other browser as a CSV file, choose it here, and delete it afterwards."), button(tr("Choose file"), () => send("passwords_import")))),
    ...(batches.length ? [title(tr("Brought into this profile")), card(...batches.map(b => option(b.from, `${new Date(b.at * 1000).toLocaleString(LOCALE, { dateStyle: "medium", timeStyle: "short" })} \u00b7 ${counted(b)}`, button(tr("Take out again"), () => send("bring_undo", { at: b.at, from: b.from })))))] : []),
    el("p", { textContent: tr("Dust only reads the files of other browsers. Cookies stay there, so you sign in to websites once more.") }),
    el("p", { textContent: tr("Take out again removes imported addresses and extensions awaiting review, and restores imported settings you have not changed. Extensions you enabled are kept.") }));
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
