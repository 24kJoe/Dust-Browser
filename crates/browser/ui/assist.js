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
  private: tr("In private windows only a model on this computer can answer."), setup: tr("Choose who answers first."),
};
let talk = [], answering = false, withPage = true, draft = "";

const skillsNow = () => [...state.settings.assistant.skills, ...SKILLS.filter(s => !state.settings.assistant.skills.some(own => own.name.toLowerCase() === s.name.toLowerCase()))];
const assist = (what, more = {}) => send("assist", { ask: { do: what, ...more } });
const isSetUp = () => { const a = state.settings.assistant; return a.who === "Here" ? !!a.here : a.key; };

function sayTurn(turn) {
  const node = el("div", { className: `turn ${turn.who}` });
  if (turn.who === "me") {
    node.append(el("p", { dir: "auto", textContent: turn.text }));
    if (turn.page) node.append(el("small", { dir: "auto", textContent: turn.page.known ? tr("About the page from before") : turn.page.cut ? tr("With \"{0}\": the first {1} words", turn.page.title, turn.page.words.toLocaleString(LOCALE)) : tr("With \"{0}\": {1} words", turn.page.title, turn.page.words.toLocaleString(LOCALE)) }));
  } else {
    node.append(el("p", { dir: "auto", textContent: turn.text }));
    if (!turn.text && !turn.end) node.append(el("span", { className: "waiting", role: "status", textContent: tr("Reading\u2026") }));
    if (turn.end && turn.end !== "done") node.append(el("small", { role: "status", textContent: ENDS[turn.end] ?? ENDS.failed }));
    if (turn.end && turn.text) node.append(icon("\uE8C8", tr("Copy the answer"), e => { navigator.clipboard.writeText(turn.text); const b = e.currentTarget; b.textContent = "\uE73E"; setTimeout(() => { b.textContent = "\uE8C8"; }, 1200); }, "quiet"));
  }
  return node;
}
function drawTalk(all = true) {
  const log = $("talk");
  if (!log) return;
  // Follows the answer, unless the person scrolled up to read.
  const body = $("panel-body"), atEnd = body.scrollHeight - body.scrollTop - body.clientHeight < 60;
  if (all) {
    log.replaceChildren(...(talk.length ? talk.map(sayTurn) : [nothing("\uE8BD", state.settings.assistant.who === "Here" ? tr("Ask about this page, or anything else. Everything stays on this computer.") : tr("Ask about this page, or anything else. Nothing is sent before you press Send."))]));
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
  assist("ask", { text, page: withPage && state.view === "web" });
  drawTalk();
  syncPanel();
}
function heardAssist(data) {
  const last = talk.at(-1);
  if (data.type === "assist_forgotten") { talk = []; answering = false; drawTalk(); return syncPanel(); }
  if (data.type === "assist_models") return showModels(data.found);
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

function assistantPanel() {
  const box = el("textarea", { id: "ask", className: "box", rows: 2, dir: "auto", placeholder: tr("Ask something, or / for a skill"), ariaLabel: tr("Question"), value: draft, maxLength: 20000 });
  const go = button(tr("Send"), () => { if (answering) return assist("stop"); ask(box.value); if (answering) { box.value = draft = ""; } offer(); box.focus(); }, "primary");
  const anew = button(tr("New conversation"), () => { forgetTalk(); box.focus(); }), [page, line] = tick("", { checked: withPage, onchange: e => { withPage = e.target.checked; syncPanel(); } });
  const words = el("span", { dir: "auto" }), where = el("small", { className: "why" }), skills = el("div", { className: "skills", role: "group", ariaLabel: tr("Skills") });
  const setup = el("div", { className: "setup" }, el("p", { textContent: tr("Two ways: Claude with a key of your own, or a model on this computer that sends nothing away.") }), button(tr("Choose who answers"), () => openAi(), "primary"));
  line.append(words);
  const offer = () => {
    const typed = box.value.startsWith("/") ? box.value.slice(1).toLowerCase() : null;
    if (!box.value || typed !== null) skills.replaceChildren(...skillsNow().filter(s => !typed || s.name.toLowerCase().startsWith(typed)).map(s => {
      const b = button(s.name, () => { ask(s.text); box.value = draft = ""; offer(); });
      b.title = s.text; b.disabled = answering;
      return b;
    }));
    skills.hidden = !!box.value && typed === null;
  };
  box.oninput = () => { draft = box.value; offer(); };
  box.onkeydown = e => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); if (!answering) go.click(); }
    if (e.key === "Escape" && answering) { e.stopPropagation(); assist("stop"); }
  };
  let shown = "";
  syncPanel = () => {
    const a = state.settings.assistant, here = a.who === "Here", ready = isSetUp() && !(state.private && !here), web = state.view === "web";
    setup.hidden = isSetUp();
    box.disabled = !ready;
    go.disabled = !ready;
    go.textContent = answering ? tr("Stop") : tr("Send");
    anew.hidden = !talk.length;
    page.disabled = !web;
    page.checked = withPage && web;
    const tab = state.tabs.find(t => t.id === state.active);
    words.textContent = web ? tr("Send this page along: {0}", tab?.title ?? "") : tr("There is no page here to send along.");
    where.textContent = !isSetUp() ? "" : state.private && !here ? ENDS.private : here ? tr("{0} answers on this computer. Nothing leaves it.", a.here)
      : page.checked ? tr("Goes to Anthropic: your question and the words that can be seen on the page, also a draft in an editor. What stands in the boxes of forms isn't among them.") : tr("Goes to Anthropic: your question.");
    const key = JSON.stringify([a.skills, answering, a.who]);
    if (key !== shown) { shown = key; offer(); if (!talk.length) drawTalk(); }
  };
  queueMicrotask(() => { drawTalk(); syncPanel(); if (!box.disabled) box.focus(); });
  return [el("div", { id: "talk", role: "log", ariaLive: "polite" }), el("div", { id: "asking" }, setup, skills, box, line, where, el("div", { className: "actions" }, anew, go))];
}
Object.assign(panels, { tasks: tasksPanel, assistant: assistantPanel });
Object.assign(PANEL_NAMES, { tasks: tr("Task manager"), assistant: tr("Assistant") });
const openAi = () => { send("show_view", { name: "settings" }); settingsAt = "ai"; if (state.view === "settings") openSection("ai"); };

// Its settings

let modelsHere = null, showModels = found => { modelsHere = found; };
const openSite = url => send("go", { text: url, new_tab: true });
function aiSettings() {
  const only = (node, when) => follow(node, s => { node.hidden = !when(s.assistant, s); });
  const on = a => a.on, claude = a => a.on && a.who === "Claude", here = a => a.on && a.who === "Here";
  const key = el("input", { type: "password", className: "box", autocomplete: "off", spellcheck: false, dir: "ltr", placeholder: "sk-ant-\u2026", ariaLabel: tr("Key") });
  const keep = el("form", { className: "limit-new" }, key, el("button", { type: "submit", className: "primary", textContent: tr("Save") }));
  keep.onsubmit = e => { e.preventDefault(); if (key.value.trim()) assist("key", { key: key.value }); key.value = ""; };
  const drop = button(tr("Forget the key"), () => assist("key", { key: "" })), keyLine = option(tr("Your key"), "", [keep, drop], "api key claude anthropic"), keyWords = el("small");
  keyLine.querySelector(".words").append(follow(keyWords, s => {
    const has = s.assistant.key;
    [keep.hidden, drop.hidden] = [has, !has];
    keyWords.textContent = has ? tr("Saved, sealed with your Windows account. Dust never shows it again.") : tr("Your account at Anthropic is billed for what you ask. The key is sealed with your Windows account and goes nowhere but to Anthropic.");
  }));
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
    option(tr("AI in Dust"), tr("Off, Dust has no AI: no button, nothing sent, nothing loaded. On, an assistant stands beside the page. It reads and answers, and can't press, buy or send anything."), onOff(tr("AI in Dust"), s => s.assistant.on, v => assist("on", { on: v })), "ai assistant claude gemini copilot chatbot disable block"),
    only(option(tr("Who answers"), tr("Claude knows more. A model on this computer keeps everything here and also works in private windows."), segments(tr("Who answers"), [["Claude", "Claude"], ["Here", tr("This computer")]], s => s.assistant.who, v => assist("who", { who: v })), "claude ollama local"), on),
    only(keyLine, claude),
    only(option(tr("Model"), "", list(Object.entries(MODELS).map(([id, [name, says]]) => [id, `${name}: ${says}`]), s => s.assistant.model, v => assist("model", { model: v }), "ai-model"), "opus sonnet haiku"), claude),
    only(option(tr("Where to get a key"), tr("From your own account in the Claude Console. It isn't the same as a subscription to the Claude app."), button(tr("Open"), () => openSite("https://platform.claude.com/settings/keys"))), a => claude(a) && !a.key),
    only(local, here),
    only(option(tr("The assistant"), tr("Its button is in the toolbar."), button(tr("Open"), () => openPanel("assistant"), "primary")), on),
    googleLine,
    option(tr("Apps connected to Google's AI"), tr("Google keeps these in your account, not in the browser. Its help shows how to disconnect them."), button(tr("Open Google's help"), () => openSite("https://support.google.com/websearch/answer/16859283")), "gmail drive calendar google connected apps"),
    skills,
  ];
}
