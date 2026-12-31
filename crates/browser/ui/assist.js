"use strict";
// The assistant beside the page, what each tab takes, and the fonts of this computer.

// Fonts

let fontNames = null;
const fontPicks = new Set();
/** Dust's own choices come first, and the fonts of this computer below them once they are known. `own` turns a name into a value. */
function fontPick(label, first, own, read, change) {
  const pick = pickOne(label, first, change);
  pick.classList.add("fonts");
  const fill = () => {
    const now = read(), known = new Set(first.map(([v]) => String(v)));
    const all = [...first, ...(fontNames ?? []).map(n => [own(n), n])];
    if (!known.has(now) && !fontNames?.some(n => own(n) === now)) all.push([now, now.replace(/^own:/, "")]);
    pick.replaceChildren(...all.map(([value, text]) => el("option", { value, textContent: text })));
    pick.value = now;
  };
  pick.fill = fill;
  pick.mark = () => { if (![...pick.options].some(o => o.value === read())) fill(); pick.value = read(); };
  fill();
  fontPicks.add(pick);
  if (!fontNames) send("fonts");
  return pick;
}
function showFonts({ names }) {
  fontNames = names;
  for (const pick of fontPicks) if (pick.isConnected) pick.fill(); else fontPicks.delete(pick);
  syncPanel();
}
const dustFonts = label => fontPick(label, Object.entries(FONTS).map(([value, [name]]) => [value, name]), n => `own:${n}`, () => state.look.style.font, v => setLook(l => { l.style.font = v; }));
const siteFonts = label => fontPick(label, [["", tr("As each site wants")]], n => n, () => state.settings.site_font, v => choose("site_font", v));

/** Fonts that websites are pleasant to read in. Those that this computer lacks are left out once that is known. */
const SITE_FONTS = ["", "Segoe UI", "Arial", "Verdana", "Calibri", "Candara", "Trebuchet MS", "Georgia", "Cambria", "Palatino Linotype", "Bahnschrift", "Comic Sans MS"];
/** Fonts as cards, each written in itself. `items` are a value, a name and the letters. */
function fontCards(label, items, read, change, follow) {
  const node = el("div", { className: "font-cards", role: "group", ariaLabel: label }, ...items.map(([value, name, face]) => {
    const b = button("", () => change(value), "font-card"), sample = el("span", { className: "sample", ariaHidden: "true", textContent: LOCALE?.startsWith("ar") ? "أبج" : "Aa" });
    sample.style.fontFamily = face;
    b.dataset.font = value;
    b.append(sample, el("span", { textContent: name }));
    return b;
  }));
  return follow(node, () => { for (const b of node.children) { b.ariaPressed = String(b.dataset.font === read()); b.hidden = label === tr("Font of websites") && !!b.dataset.font && !!fontNames && !fontNames.includes(b.dataset.font) && b.dataset.font !== read(); } });
}

// What each tab takes

const PARTS = {
  dust: ["\uE737", tr("Dust itself")], engine: ["\uE774", tr("The engine")], graphics: ["\uE7F4", tr("Graphics")],
  helper: ["\uE90F", tr("Network and sound")], page: ["\uE7C3", tr("Dust's own pages")],
};
const share = n => new Intl.NumberFormat(LOCALE, { maximumFractionDigits: n < 10 ? 1 : 0 }).format(n);
const taskRows = new Map();
let taskOrder = "mb", lastTasks = null;
const weight = mb => mb >= 1024 ? tr("{0} GB", new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1 }).format(mb / 1024)) : tr("{0} MB", mb.toLocaleString(LOCALE));
function tasksPanel() {
  taskRows.clear();
  const again = () => { if (state?.panel !== "tasks" || !$("tasks")) return; if (!document.hidden) send("tasks"); setTimeout(again, 2000); };
  setTimeout(again);
  const fact = (id, glyph, label) => el("div", { className: "task-fact" }, el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("strong", { id, textContent: "\u2013" }), el("small", { textContent: label }));
  const sorts = segments(tr("Order"), [["mb", tr("Memory")], ["cpu", tr("Processor")]], () => taskOrder, v => { taskOrder = v; sorts.mark?.(v); if (lastTasks) showTasks(lastTasks); });
  return [el("div", { className: "task-facts" }, fact("task-memory", "\uE9D9", tr("Memory")), fact("task-cpu", "\uE945", tr("Processor")), fact("task-asleep", "\uE708", tr("Asleep"))),
    el("div", { id: "task-bar", ariaHidden: "true" }, el("i", { className: "pages" }), el("i", { className: "own" })),
    el("div", { className: "task-key", ariaHidden: "true" }, el("span", {}, el("i", { className: "pages" }), tr("Tabs")), el("span", {}, el("i", { className: "own" }), tr("Dust itself"))),
    el("p", { id: "tasks-all", role: "status" }), sorts,
    el("div", { id: "tasks" }, el("h3", { textContent: tr("Tabs") }), el("div", { id: "task-tabs", role: "list" }), el("h3", { textContent: tr("Behind the scenes") }), el("div", { id: "task-rest", role: "list" })),
    el("p", { className: "why", textContent: tr("Windows lists these under the name of the engine, because every site runs in a process of its own. If one stops, the others go on. All of them belong to Dust and end with it.") })];
}
function showTasks(news) {
  const { tabs, rest, mb, count, closed } = lastTasks = news;
  if (!$("tasks")) return;
  const all = [...tabs, ...rest], sumOf = (list, what) => list.reduce((n, t) => n + t[what], 0), most = Math.max(1, ...all.map(t => t[taskOrder]));
  $("task-memory").textContent = weight(mb);
  $("task-cpu").textContent = `${share(Math.min(100, sumOf(all, "cpu")))}%`;
  $("task-asleep").textContent = closed.toLocaleString(LOCALE);
  $("task-bar").children[0].style.flexGrow = sumOf(tabs, "mb");
  $("task-bar").children[1].style.flexGrow = sumOf(rest, "mb");
  $("tasks-all").textContent = [tr("{0} MB in {1} processes.", mb.toLocaleString(LOCALE), count), closed ? tr("{0} sleeping tabs take nothing.", closed) : ""].filter(Boolean).join(" ");
  const seen = new Set();
  const row = (key, glyph, names, t, id) => {
    seen.add(key);
    let r = taskRows.get(key);
    if (!r) {
      const words = el("span", { className: "words" }), numbers = el("span", { className: "numbers" }), face = el("span", { className: "face" }), level = el("span", { className: "level", ariaHidden: "true" }, el("i"));
      const end = id === undefined ? null : icon("\uE711", "", () => { end.disabled = true; send("end_task", { id }); setTimeout(() => send("tasks"), 400); }, "end");
      const open = id === undefined ? el("div", { className: "open" }) : button("", () => send("go_to_tab", { id }), "open");
      open.append(face, words, numbers, level);
      r = { node: el("div", { className: "task", role: "listitem" }, open, ...(end ? [end] : [])), words, numbers, end, face, level };
      taskRows.set(key, r);
    }
    const picture = (id !== undefined && tabIcons.get(id)) || glyph;
    if (r.picture !== picture) { r.picture = picture; r.face.classList.toggle("icon", !picture.startsWith("data:")); r.face.replaceChildren(picture.startsWith("data:") ? el("img", { src: picture, alt: "" }) : picture); }
    r.words.replaceChildren(el("span", { dir: "auto", textContent: names[0] ?? "" }), ...(names.length > 1 ? [el("small", { dir: "auto", textContent: tr("Together with {0}", names.slice(1).join(LOCALE.startsWith("ar") ? "\u060c " : ", ")) })] : []));
    r.words.title = names.join("\n");
    r.numbers.replaceChildren(el("b", { textContent: weight(t.mb) }), el("small", { textContent: tr("{0}% processor", share(t.cpu)) }));
    r.level.firstChild.style.width = `${Math.max(1, t[taskOrder] / most * 100)}%`;
    // What stands out is worth a look.
    r.node.classList.toggle("heavy", t.mb >= 700 || t.cpu >= 25);
    if (r.end) { r.end.title = r.end.ariaLabel = tr("End {0}", names[0] ?? ""); }
    return r.node;
  };
  const by = list => list.toSorted((a, b) => b[taskOrder] - a[taskOrder]);
  const nodes = [[$("task-tabs"), by(tabs).map(t => row(`tab ${t.ids.join()}`, "\uE774", t.names, t, t.ids[0]))], [$("task-rest"), by(rest).map(r => row(r.kind, PARTS[r.kind][0], [PARTS[r.kind][1]], r))]];
  for (const [key, r] of taskRows) if (!seen.has(key)) { r.node.remove(); taskRows.delete(key); }
  // Moved only when the order changed, so that the keyboard keeps its place.
  for (const [list, rows] of nodes) rows.forEach((n, i) => { if (list.children[i] !== n) list.insertBefore(n, list.children[i] ?? null); });
}

// The assistant

const MODELS = { "claude-opus-5-6": ["Claude Opus 5.6", tr("the most able")], "claude-sonnet-5-6": ["Claude Sonnet 5.6", tr("fast and able")], "claude-haiku-5-5": ["Claude Haiku 5.5", tr("the fastest and cheapest")] };
/** What Dust can ask by itself. The person's own ones come before them. */
const SKILLS = [
  { name: tr("Summarize"), text: tr("Summarize this page in a few short points.") },
  { name: tr("Explain simply"), text: tr("Explain what this page says in simple words, for someone new to the subject.") },
  { name: tr("Is it a trick?"), text: tr("Look at this page for signs of a scam or a false claim: hurry, a price too good, an address that doesn't fit the name, requests for passwords or payment. Say what you see and how sure you are.") },
  { name: tr("What do I agree to?"), text: tr("Which terms, costs, deadlines or permissions on this page should I know before I agree?") },
];
const ENDS = {
  long: tr("The answer was longer than one answer can be. Ask it to go on."), declined: tr("The model declined to answer this."), stopped: tr("Stopped."),
  offline: tr("Nobody answered. Check your connection, or whether the model on this computer is running."), key: tr("The key wasn't accepted. Check it in the settings."),
  limit: tr("Your account has nothing left to pay with, or asked too often. Try again later."), busy: tr("The service has trouble right now. Try again in a moment."),
  model: tr("This model isn't there. Choose another one in the settings."), too_long: tr("This is more than the model can read at once. Try without the page."), failed: tr("This question wasn't accepted. Start a new conversation and ask again."),
  private: tr("In private windows only a model on this computer can answer."), setup: tr("Choose who answers first."), account: tr("The free question from this network was used today."),
};
let talk = [], answering = false, withPage = true, draft = "";
/** The conversations from before, and whether they are shown in place of the present one. */
let before = [], showsBefore = false, drawBefore = () => {};
/** Without a page: beginnings to finish, so that no question is spent on them. */
const BEGINNINGS = [[tr("Help me write"), tr("Write for me:")], [tr("Think a problem through"), tr("Help me think through this problem:")], [tr("Explain something"), tr("Explain in simple words:")]];

/** Assistants with a website of their own. They open beside the page, and nobody needs a key for them. */
const SITES = ["Gemini", "Copilot", "ChatGPT", "Claude"];
const chosenHelper = () => { const a = state.settings.assistant; return !a.on ? "" : a.beside ?? a.who; };
/** Who can be asked, as a row of buttons. */
function helpers(chosen) {
  const node = el("div", { className: "helpers", role: "group", ariaLabel: tr("Who answers") }, ...["Dust", ...SITES].map(name => {
    const b = button(name, () => { if (name === "Dust") { assist("on", { on: true }); assist("who", { who: "Dust" }); } else assist("site", { site: name }); chosen(name); });
    b.dataset.helper = name;
    return b;
  }));
  node.mark = () => { for (const b of node.children) b.ariaPressed = String(b.dataset.helper === chosenHelper()); return node; };
  return node.mark();
}
/** The same at the top of the panel, and above an assistant that is open beside the page: one press changes who answers. */
function whoRow() {
  const node = el("div", { className: "who-row", role: "group", ariaLabel: tr("Who answers") });
  const now = () => { const a = state.settings.assistant; return a.beside ?? (a.who === "Claude" ? "Key" : a.who); };
  const pick = name => {
    if (SITES.includes(name)) { assist("site", { site: name }); return assist("beside", { stay: true }); }
    showsBefore = false;
    assist("panel", { who: name === "Key" ? "Claude" : name });
    if (name === "Here" && !state.settings.assistant.here) openAi();
  };
  const signs = { Key: ["\uE8D7", tr("Claude, with your key")], Here: ["\uE7F8", tr("This computer")] };
  let shown = "";
  node.mark = () => {
    const names = ["Dust", ...SITES, ...(state.settings.assistant.claude_key ? ["Key"] : []), "Here"], key = names.join();
    if (key !== shown) {
      shown = key;
      node.replaceChildren(...names.map(name => { const b = signs[name] ? icon(...signs[name], () => pick(name)) : button(name === "Gemini" ? tr("Gemini web") : name, () => pick(name)); b.dataset.who = name; if (name === "Gemini") b.title = tr("Opens Google's Gemini web app. Gemini in Chrome is a separate Chrome feature."); return b; }));
    }
    for (const b of node.children) b.ariaPressed = String(b.dataset.who === now());
    return node;
  };
  return node.mark();
}
const skillsNow = () => [...state.settings.assistant.skills, ...SKILLS.filter(s => !state.settings.assistant.skills.some(own => own.name.toLowerCase() === s.name.toLowerCase()))];
const assist = (what, more = {}) => send("assist", { ask: { do: what, ...more } });
const isSetUp = () => { const a = state.settings.assistant; return !a.beside && !!(a.who === "Here" ? !!a.here : a.key || a.who === "Dust" && a.trial); };

function sayTurn(turn) {
  const node = el("div", { className: `turn ${turn.who}` });
  if (turn.who === "me") {
    node.append(el("p", { dir: "auto", textContent: turn.text }));
    if (turn.page) node.append(el("small", { dir: "auto", textContent: turn.page.known ? tr("About the page from before") : turn.page.seen ? tr("With a picture of \"{0}\"", turn.page.title) : !turn.page.words ? tr("\"{0}\" has no text that can be read", turn.page.title) : turn.page.cut ? tr("With \"{0}\": the first {1} words", turn.page.title, turn.page.words.toLocaleString(LOCALE)) : tr("With \"{0}\": {1} words", turn.page.title, turn.page.words.toLocaleString(LOCALE)) }));
  } else {
    node.append(el("p", { dir: "auto", textContent: turn.text }));
    if (!turn.text && !turn.end) node.append(el("span", { className: "waiting", role: "status", textContent: tr("Reading\u2026") }));
    if (turn.end && turn.end !== "done") node.append(el("small", { role: "status", textContent: turn.end === "key" && state.settings.assistant.who === "Dust" ? tr("Your account no longer knows this Dust. Connect it again.") : ENDS[turn.end] ?? ENDS.failed }));
    if (turn.end && turn.text) node.append(icon("\uE8C8", tr("Copy the answer"), e => { navigator.clipboard.writeText(turn.text); const b = e.currentTarget; b.textContent = "\uE73E"; setTimeout(() => { b.textContent = "\uE8C8"; }, 1200); }, "quiet"));
  }
  return node;
}
function beginning() {
  const a = state.settings.assistant, name = state.settings.account.name?.trim().split(/\s+/)[0];
  if (a.beside) return el("div", { className: "begin" }, logo(), el("p", { textContent: tr("{0} opens beside the page", a.beside) }), el("small", { textContent: tr("Its conversations are in your own account there.") }));
  return el("div", { className: "begin" }, logo(), el("p", { dir: "auto", textContent: name && !state.private ? tr("Hi {0}, what would you like to know?", name) : tr("What would you like to know?") }));
}
function drawTalk(all = true) {
  const log = $("talk");
  if (!log) return;
  // Follows the answer, unless the person scrolled up to read.
  const body = $("panel-body"), atEnd = body.scrollHeight - body.scrollTop - body.clientHeight < 60;
  if (all) {
    log.replaceChildren(...(talk.length ? talk.map(sayTurn) : [beginning()]));
  } else log.lastElementChild?.replaceWith(sayTurn(talk.at(-1)));
  if (atEnd || all) body.scrollTop = body.scrollHeight;
}
function ask(text) {
  text = text.trim();
  if (!text || answering) return;
  // A skill can be called by its name, with more words after it.
  if (text.startsWith("/")) {
    const skill = skillsNow().sort((a, b) => b.name.length - a.name.length).find(s => text.slice(1).toLowerCase().startsWith(s.name.toLowerCase()));
    if (skill) text = [skill.text, text.slice(1 + skill.name.length).trim()].filter(Boolean).join("\n");
  }
  talk.push({ who: "me", text }, { who: "it", text: "" });
  answering = true;
  // Asking is what switches it on. Before that nothing is sent.
  if (!state.settings.assistant.on) assist("on", { on: true });
  assist("ask", { text, page: withPage && state.view === "web" });
  drawTalk();
  syncPanel();
}
function heardAssist(data) {
  const last = talk.at(-1);
  if (data.type === "assist_forgotten") { talk = []; answering = false; drawTalk(); return syncPanel(); }
  if (data.type === "assist_models") return showModels(data.found);
  if (data.type === "assist_talks") { before = data.list; return drawBefore(); }
  if (data.type === "assist_opened") {
    talk = data.lines.map(l => l.mine ? { who: "me", text: l.text, page: l.page } : { who: "it", text: l.text, end: "done" });
    answering = showsBefore = false;
    drawTalk();
    return syncPanel();
  }
  if (last?.who !== "it" || last.end) return;
  if (data.type === "assist_page") { talk.at(-2).page = data.page; return drawTalk(); }
  if (data.type === "assist") { last.text += data.part; return drawTalk(false); }
  last.end = data.end;
  answering = false;
  drawTalk(false);
  syncPanel();
}
function forgetTalk() {
  talk = []; answering = false;
  assist("forget");
  drawTalk();
  syncPanel();
}

/** The conversations from before, by day. They are only on this computer. */
function talksList() {
  const search = el("input", { className: "box", placeholder: tr("Search conversations"), ariaLabel: tr("Search conversations"), spellcheck: false }), list = el("div");
  const all = button(tr("Delete all"), () => assist("drop_talks"), "soft wide"), note = el("small", { className: "why", textContent: tr("Kept on this computer only.") });
  const node = el("div", { id: "talks" }, search, list, all, note);
  drawBefore = () => {
    if (!node.isConnected) return;
    const wanted = search.value.trim().toLowerCase(), found = before.filter(t => !wanted || `${t.title} ${t.page ?? ""}`.toLowerCase().includes(wanted));
    list.replaceChildren(...byDay(found, t => {
      const open = button("", () => assist("open_talk", { talk: t.id }), "open"), time = new Date(t.at * 1000).toLocaleTimeString(LOCALE, { timeStyle: "short" });
      open.append(el("span", { className: "words" }, el("span", { dir: "auto", textContent: t.title }), el("small", { dir: RTL ? "rtl" : "auto", textContent: t.page ? `${time} \u00B7 ${t.page}` : time })));
      open.title = t.title;
      return el("div", { className: "row" }, open, icon("\uE74D", tr("Delete {0}", t.title), () => assist("drop_talk", { talk: t.id }), "quiet"));
    }));
    if (!found.length) list.append(state.private ? nothing("\uE727", tr("Private windows keep no conversations.")) : wanted ? nothing("\uE721", tr("Nothing matches.")) : nothing("\uE81C", state.settings.assistant.keeps ? tr("Your conversations appear here.") : tr("Conversations aren't kept. You can switch that on in the settings.")));
    search.hidden = before.length < 6 && !wanted;
    all.hidden = note.hidden = !before.length;
  };
  search.oninput = drawBefore;
  return node;
}

function assistantPanel() {
  const box = el("textarea", { id: "ask", rows: 1, dir: "auto", placeholder: tr("Ask anything"), ariaLabel: tr("Question"), value: draft, maxLength: 20000 });
  const go = icon("\uE74A", tr("Send"), () => { if (answering) return assist("stop"); ask(box.value); if (answering) { box.value = draft = ""; } offer(); box.focus(); }, "primary go");
  const who = whoRow(), past = talksList(), log = el("div", { id: "talk", role: "log", ariaLive: "polite" });
  const show = on => { showsBefore = on; if (on) assist("talks"); syncPanel(); if (on) drawBefore(); else { drawTalk(); box.focus(); } };
  const anew = icon("\uE710", tr("New conversation"), () => { forgetTalk(); show(false); });
  const history = icon("\uE81C", tr("Conversations"), () => show(!showsBefore));
  $("panel-tools").replaceChildren(anew, history, icon("\uE713", tr("Settings of the assistant"), openAi));
  // The page that goes along stands by its name beside the question, and one press leaves it out.
  const page = button("", () => { withPage = !withPage; syncPanel(); box.focus(); }, "with-page"), pageSign = el("span", { className: "icon", ariaHidden: "true" }), pageName = el("span", { className: "name", dir: "auto" }), pageEnd = el("span", { className: "icon end", ariaHidden: "true" });
  page.append(pageSign, pageName, pageEnd);
  const where = el("small", { className: "why" }), skills = el("div", { className: "skills", role: "group", ariaLabel: tr("Skills") });
  const words = el("p"), start = button("", () => { if (state.settings.assistant.beside) assist("beside", { stay: true }); else accountAsk("connect"); }, "primary"), setup = el("div", { className: "setup" }, words, start);
  const offer = () => {
    const typed = box.value.startsWith("/") ? box.value.slice(1).toLowerCase() : null, own = state.settings.assistant.skills;
    const chip = (name, title, does) => { const b = button(name, does); b.title = title; b.disabled = answering; return b; };
    const skill = s => chip(s.name, s.text, () => { ask(s.text); box.value = draft = ""; offer(); });
    const begin = ([name, text]) => chip(name, text, () => { box.value = draft = `${text} `; box.oninput(); box.focus(); box.setSelectionRange(draft.length, draft.length); });
    skills.replaceChildren(...(typed !== null ? skillsNow().filter(s => s.name.toLowerCase().startsWith(typed)).map(skill) : withPage && state.view === "web" ? skillsNow().slice(0, Math.max(4, own.length)).map(skill) : [...own.map(skill), ...BEGINNINGS.map(begin)]));
    // Something to begin with, and later only for who asks with a stroke.
    skills.hidden = showsBefore || !isSetUp() || typed === null && (!!box.value || talk.length > 0);
  };
  box.oninput = () => { draft = box.value; offer(); go.disabled = !answering && !box.value.trim(); };
  box.onkeydown = e => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); if (!answering) go.click(); }
    if (e.key === "Escape" && answering) { e.stopPropagation(); assist("stop"); }
  };
  const composer = el("div", { className: "composer" }, box, el("div", { className: "tools" }, page, go)), asking = el("div", { id: "asking" }, setup, skills, composer, where);
  let shown = "";
  syncPanel = () => {
    const a = state.settings.assistant, here = a.who === "Here", set = isSetUp(), ready = set && !(state.private && !here), web = state.view === "web", along = withPage && web;
    who.mark();
    past.hidden = !showsBefore;
    log.hidden = asking.hidden = showsBefore;
    history.ariaPressed = String(showsBefore);
    setup.hidden = set;
    const dust = a.who === "Dust";
    words.hidden = !!a.beside || !dust;
    words.textContent = tr("That was your free question. A free account gives you up to 40 a day, and keeps your settings.");
    start.textContent = a.beside ? tr("Open {0}", a.beside) : tr("Make an account");
    start.hidden = !a.beside && !dust;
    composer.hidden = !!a.beside;
    box.disabled = !ready;
    go.disabled = !ready || !answering && !box.value.trim();
    go.textContent = answering ? "\uE71A" : "\uE74A";
    go.title = go.ariaLabel = answering ? tr("Stop") : tr("Send");
    anew.hidden = !talk.length && !showsBefore;
    const tab = state.tabs.find(t => t.id === state.active), sign = tabIcons.get(state.active) ?? "\uE774";
    page.hidden = !web;
    page.ariaPressed = String(along);
    page.title = tr("Send this page along: {0}", tab?.title ?? "");
    pageName.textContent = along ? tab?.title ?? "" : tr("Add this page");
    pageEnd.textContent = along ? "\uE711" : "\uE710";
    pageSign.hidden = !along;
    if (pageSign.dataset.shown !== sign) { pageSign.dataset.shown = sign; pageSign.replaceChildren(sign.startsWith("data:") ? el("img", { src: sign, alt: "" }) : sign); }
    // One short line says where it goes. All of it is there for who rests on it.
    where.hidden = !set;
    where.textContent = state.private && !here ? ENDS.private : here ? tr("Stays on this computer") : a.who === "Dust" && !a.key ? tr("One free question without an account") : a.who === "Dust" ? along ? tr("Your question and this page's text go to free services") : tr("Your question goes to free services") : along ? tr("Your question and this page's text go to Anthropic") : tr("Your question goes to Anthropic");
    where.title = a.who === "Dust" ? tr("Dust's website passes it on to a free AI service and keeps nothing. Free services may read what they get. A page's text only goes to those that aren't known to learn from it.") : here ? tr("{0} answers on this computer. Nothing leaves it.", a.here) : along ? tr("Goes to Anthropic: your question and the words that can be seen on the page, also a draft in an editor. What stands in the boxes of forms isn't among them.") : "";
    const key = JSON.stringify([a.on, a.beside, set, a.skills, answering, a.who, a.key, talk.length > 0, along, showsBefore, state.settings.account.name]);
    if (key !== shown) { shown = key; offer(); if (!talk.length) drawTalk(); }
  };
  showsBefore = false;
  queueMicrotask(() => { drawTalk(); syncPanel(); if (!box.disabled) box.focus(); });
  return [who, past, log, asking];
}
Object.assign(panels, { tasks: tasksPanel, assistant: assistantPanel });
Object.assign(PANEL_NAMES, { tasks: tr("Task manager"), assistant: tr("Assistant") });
const openAi = () => { send("show_view", { name: "settings" }); settingsAt = "ai"; if (state.view === "settings") openSection("ai"); };

// Its settings

let modelsHere = null, showModels = found => { modelsHere = found; };
const openSite = url => send("go", { text: url, new_tab: true });
function aiSettings() {
  const only = (node, when) => follow(node, s => { node.hidden = !when(s.assistant, s); });
  const on = a => a.on, claude = a => a.on && !a.beside && a.who === "Claude" && a.claude_key, dust = a => a.on && !a.beside && a.who === "Dust", here = a => a.on && !a.beside && a.who === "Here";
  const keyLine = option(tr("Your key"), tr("Saved, sealed with your Windows account. Dust never shows it again."), button(tr("Forget the key"), () => { assist("key", { key: "" }); assist("who", { who: "Dust" }); }), "api key claude anthropic");
  const models = pickOne(tr("Model"), [], v => assist("here", { model: v })), found = el("small", { role: "status" });
  const local = option(tr("Model on this computer"), "", [models, button(tr("Look again"), () => { found.textContent = tr("Looking\u2026"); assist("look"); })], "ollama local offline on-device model");
  local.querySelector(".words").append(found);
  showModels = list => {
    modelsHere = list;
    const now = state.settings.assistant.here, all = [...new Set([...(list ?? []), ...(now ? [now] : [])])];
    models.replaceChildren(...all.map(n => el("option", { value: n, textContent: n })));
    models.value = now;
    models.hidden = !all.length;
    found.textContent = !list ? tr("Ollama isn't running on this computer. Start it, or install it from ollama.com, and look again.") : !list.length ? tr("Ollama runs but has no model yet. Load one there and look again. Dust never loads a model by itself.") : tr("Found through Ollama. Nothing you ask leaves this computer.");
  };
  follow(models, s => { if (models.options.length) { if (![...models.options].some(o => o.value === s.assistant.here)) showModels(modelsHere); models.value = s.assistant.here; } });
  let looked = false;
  follow(local, s => { if (s.assistant.on && s.assistant.who === "Here" && !looked) { looked = true; found.textContent = tr("Looking\u2026"); assist("look"); } });

  const skills = el("div", { id: "skills" });
  let shown = "", editing = null;
  const drawSkills = () => {
    const own = state.settings.assistant.skills, old = own.find(s => s.name === editing);
    const name = el("input", { className: "box", maxLength: 40, placeholder: tr("Name"), ariaLabel: tr("Name of the skill"), dir: "auto", value: old?.name ?? "" });
    const text = el("textarea", { className: "box", rows: 3, maxLength: 4000, placeholder: tr("What it should ask, for example: list the ingredients for two people"), ariaLabel: tr("What the skill asks"), dir: "auto", value: old?.text ?? "" });
    const form = el("form", { className: "skill-new" }, name, text, el("div", { className: "actions" }, ...(old ? [button(tr("Cancel"), () => { editing = null; drawSkills(); })] : []), el("button", { type: "submit", className: "primary", textContent: old ? tr("Save") : tr("Add") })));
    form.onsubmit = e => { e.preventDefault(); if (name.value.trim() && text.value.trim()) { assist("skill", { old: old?.name ?? null, name: name.value, text: text.value }); editing = null; } };
    skills.replaceChildren(el("h2", { textContent: tr("Skills") }), el("p", { textContent: tr("A request you use often, under a name. Press it beside a page, or type / and its name.") }),
      ...own.map(s => option(s.name, s.text, [button(tr("Change"), () => { editing = s.name; drawSkills(); skills.querySelector("form input").focus(); }), button(tr("Remove"), () => assist("drop_skill", { name: s.name }))])), form);
  };
  only(skills, on);
  follow(skills, s => { const now = JSON.stringify(s.assistant.skills); if (now !== shown) { shown = now; drawSkills(); } });

  const google = list([["Usual", tr("As Google does it")], ["Links", tr("Only links")], ["Mode", tr("AI Mode")]], s => s.search_ai, v => choose("search_ai", v), "search-ai");
  const googleLine = option(tr("AI in Google's results"), "", google, "google search ai mode overview"), googleWords = el("small");
  googleLine.querySelector(".words").append(follow(googleWords, s => {
    const is = s.engine === "Google";
    google.disabled = !is;
    googleWords.textContent = is ? tr("\"Only links\" opens Google's own page without written answers. \"AI Mode\" sends every search to Google's assistant. This works without the switch above.") : tr("Your search engine is {0}. This choice is only for Google.", s.engine);
  }));
  return [
    option(tr("AI in Dust"), tr("Answers questions about the page. Off, nothing is sent or loaded."), onOff(tr("AI in Dust"), s => s.assistant.on, v => assist("on", { on: v })), "ai assistant claude gemini copilot chatbot disable block"),
    only(option(tr("Who answers"), tr("Dust is free and answers beside the page. Gemini, Copilot, ChatGPT and Claude open beside it, with your own account there."), list([["Dust", "Dust"], ...SITES.map(n => [n, n]), ...(state.settings.assistant.claude_key ? [["Key", tr("Claude, with your key")]] : []), ["Here", tr("This computer")]], s => s.assistant.beside ?? (s.assistant.who === "Claude" ? "Key" : s.assistant.who), v => SITES.includes(v) ? assist("site", { site: v }) : assist("who", { who: v === "Key" ? "Claude" : v }), "ai-who"), "claude gemini copilot chatgpt ollama local"), on),
    only(option(tr("Beside the page"), tr("What you write there goes to that service and follows its rules. Dust sends it nothing."), button(tr("Open"), () => assist("beside", { stay: true }), "primary")), a => a.on && a.beside),
    only(option(tr("Your account"), tr("The first question is free. With a free account it is up to 40 a day."), button(tr("Connect"), () => accountAsk("connect"), "primary")), a => dust(a) && !a.key),
    only(option(tr("Your account"), tr("This Dust is connected."), button(tr("Open"), () => openSection("account"))), a => dust(a) && a.key),
    only(keyLine, claude),
    only(option(tr("Model"), "", list(Object.entries(MODELS).map(([id, [name, says]]) => [id, `${name}: ${says}`]), s => s.assistant.model, v => assist("model", { model: v }), "ai-model"), "opus sonnet haiku"), claude),
    only(local, here),
    only(option(tr("Keep conversations"), tr("On this computer only, never in private windows. Clearing the history clears them too."), [button(tr("Delete all"), () => assist("drop_talks")), onOff(tr("Keep conversations"), s => s.assistant.keeps, v => assist("keep", { on: v }))], "ai chat history conversations delete"), a => a.on && !a.beside),
    only(option(tr("The assistant"), tr("Its button is in the toolbar."), button(tr("Open"), () => openPanel("assistant"), "primary")), a => a.on && !a.beside),
    googleLine,
    option(tr("Apps connected to Google's AI"), tr("Google keeps these in your account, not in the browser. Its help shows how to disconnect them."), button(tr("Open Google's help"), () => openSite("https://support.google.com/websearch/answer/16859283")), "gmail drive calendar google connected apps"),
    skills,
  ];
}
