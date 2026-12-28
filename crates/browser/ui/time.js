// Screen time and focus: how long each site was looked at, limits, and how focus sessions went. Everything here is counted on this computer.

let timeAt = "overview", span = "week", back = 0, spent = null, timeQuery = "";
const timeParts = { overview: ["All websites", "\uE774"], limits: ["Time limits", "\uE823"], focus: ["Focus sessions", "\uE7B3"], settings: ["Settings", "\uE713"] };
const askTime = (does, more = {}) => send("time", { do: does, ...more });
const dateOf = (day, how) => new Intl.DateTimeFormat(LOCALE, { timeZone: "UTC", ...how }).format(new Date(day * 864e5));
/** Hours and minutes, short enough for a small place. */
const long = ms => {
  const all = Math.round(ms / 60000), h = Math.floor(all / 60), m = all % 60;
  return !all && ms > 0 ? tr("less than a minute") : h && m ? tr("{0} h {1} min", h, m) : h ? tr("{0} h", h) : tr("{0} min", m);
};
const nameIn = site => [...site][0]?.toUpperCase() ?? "?";
const siteFace = site => el("span", { className: "face" }, spent.icons[site] ? el("img", { src: spent.icons[site], alt: "" }) : nameIn(site));

views.time = () => {
  askTime("show");
  const nav = el("nav", { className: "marks", ariaLabel: tr("Screen time") }, el("div", { className: "part" }, ...Object.entries(timeParts).map(([name, [label, glyph]]) => {
    const b = button("", () => openTime(name));
    b.dataset.time = name;
    b.append(el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("span", { textContent: tr(label) }));
    return b;
  })));
  setTimeout(drawTime);
  return wholePage("time", tr("Screen time"), nav, el("div", { id: "time" }));
};
/** The two that are counted: every website, and what was done in focus sessions. */
function timeBoth() {
  const day = spent.days[spent.today], all = sum(spent.today, spent.today).ms;
  return el("div", { className: "time-both" }, ...[["overview", "\uE774", "All websites", all, "Every page you look at"], ["focus", "\uE7B3", "Focus sessions", day?.focus ?? 0, "Only while you focus"]].map(([name, glyph, title, ms, about]) => {
    const b = button("", () => openTime(name), "time-card");
    b.dataset.kind = name;
    b.ariaPressed = String(timeAt === name);
    b.append(el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("span", { className: "words" }, el("b", { textContent: tr(title) }), el("small", { textContent: tr(about) })), el("strong", { textContent: long(ms) }), el("small", { textContent: tr("Today") }));
    return b;
  }));
}
function openTime(name) {
  timeAt = name;
  drawTime();
  toTop();
  if (byMouse() && $("time")) play($("time"), [{ opacity: 0, transform: "translateY(5px)" }, { opacity: 1, transform: "none" }], 150);
}
function showTime(data) { spent = data; drawTime(); }
function drawTime() {
  if (!$("time")) return;
  for (const b of document.querySelectorAll("[data-time]")) if (b.dataset.time === timeAt) b.ariaCurrent = "page"; else b.removeAttribute("aria-current");
  if (!spent) return;
  $("time").replaceChildren(el("h1", { textContent: tr(timeAt === "overview" ? "Screen time" : timeParts[timeAt][0]) }), ...(timeAt === "overview" && state.settings.count_time || timeAt === "focus" ? [timeBoth()] : []), ...{ overview: timeOverview, limits: timeLimits, focus: timeFocus, settings: timeSettings }[timeAt]().flat().filter(Boolean));
}

// What was counted

const LENGTH = { day: 1, week: 7, month: 30 };
/** The time of some days together: in all, in focus sessions, for fun, and per site. */
function sum(from, to) {
  const all = { ms: 0, focus: 0, fun: 0, rest: 0, sites: {}, hours: Array(24).fill(0), days: 0 };
  for (let d = from; d <= to; d++) {
    const day = spent.days[d];
    if (!day) continue;
    if (Object.keys(day.sites).length) all.days++;
    day.hours.forEach((ms, h) => { all.hours[h] += ms; });
    for (const [site, [ms, focused]] of Object.entries(day.sites)) {
      all.ms += ms;
      all.focus += focused;
      if (spent.fun.includes(site)) all.fun += ms - focused; else all.rest += ms - focused;
      all.sites[site] = (all.sites[site] ?? 0) + ms;
    }
  }
  return all;
}
const kinds = [["focus", "In focus sessions"], ["fun", "For fun"], ["rest", "Everything else"]];

/** A small card that says what is under the mouse or the keyboard. */
function tip(node, title, rows) {
  const show = () => {
    const box = $("chart-tip"), chart = box.parentNode.getBoundingClientRect(), r = node.getBoundingClientRect();
    box.replaceChildren(el("b", { textContent: title }), ...rows.map(([kind, label, value]) => el("div", {}, ...(kind ? [el("i", { className: kind })] : []), el("span", { textContent: label }), el("strong", { textContent: value }))));
    box.hidden = false;
    box.style.left = `${Math.max(0, Math.min(chart.width - box.offsetWidth, r.left - chart.left + r.width / 2 - box.offsetWidth / 2))}px`;
  };
  node.onpointerenter = node.onfocus = show;
  node.onpointerleave = node.onblur = () => { $("chart-tip").hidden = true; };
  node.ariaLabel = [title, ...rows.map(([, label, value]) => `${label} ${value}`)].join(", ");
}
/** Columns from zero, with a few lines behind them to read their height. */
function columns(bars) {
  const most = Math.max(1, ...bars.map(b => b.parts.reduce((n, [, ms]) => n + ms, 0)));
  const step = [5, 10, 15, 30, 60, 120, 180, 240, 360, 480].find(m => most <= m * 60000 * 4) ?? 720, lines = Math.max(1, Math.ceil(most / (step * 60000))), top = lines * step * 60000;
  const grid = el("div", { className: "grid", ariaHidden: "true" }, ...Array.from({ length: lines + 1 }, (_, i) => { const line = el("span", { textContent: i ? long(i * step * 60000) : "0" }); line.style.bottom = `${i / lines * 100}%`; return line; }));
  const row = el("div", { className: "columns" }, ...bars.map(b => {
    const node = el(b.does ? "button" : "div", { className: "column", tabIndex: 0, ...(b.does ? { type: "button", onclick: b.does } : {}) }), stack = el("div", { className: "stack" });
    if (!b.does) node.role = "img";
    for (const [kind, ms] of b.parts.filter(([, ms]) => ms > 0)) { const part = el("i", { className: kind }); part.style.height = `${ms / top * 100}%`; stack.append(part); }
    node.append(stack, el("small", { ariaHidden: "true", textContent: b.name }));
    if (b.now) node.ariaCurrent = "date";
    tip(node, b.title, b.rows);
    return node;
  }));
  return el("div", { className: "chart" }, grid, row, el("div", { id: "chart-tip", hidden: true, ariaHidden: "true" }));
}

function timeOverview() {
  if (!state.settings.count_time) return [el("div", { className: "empty" }, el("span", { className: "icon", textContent: "\uE823" }), el("b", { textContent: tr("Screen time is off") }), el("p", { textContent: tr("Nothing is counted.") }), button(tr("Turn on"), () => { choose("count_time", true); setTimeout(() => askTime("show"), 60); }, "primary"))];
  const size = LENGTH[span], to = spent.today - back * size, from = to - size + 1, now = sum(from, to), before = sum(from - size, from - 1);
  const spans = segmented(tr("Time range"), [["day", tr("Day")], ["week", tr("7 days")], ["month", tr("30 days")]], name => { span = name; back = 0; drawTime(); document.querySelector(`[data-span=${name}]`).focus(); }).mark(span);
  for (const b of spans.children) b.dataset.span = b.dataset.value;
  const step = (glyph, label, by, off) => { const b = button(glyph, () => { back += by; drawTime(); }, "icon"); b.title = b.ariaLabel = tr(label); b.disabled = off; return b; };
  const when = span === "day" ? back === 0 ? tr("Today") : back === 1 ? tr("Yesterday") : dateOf(to, { weekday: "long", day: "numeric", month: "long" }) : `${dateOf(from, { day: "numeric", month: "short" })} \u2013 ${dateOf(to, { day: "numeric", month: "short" })}`;
  const oldest = Math.min(...Object.keys(spent.days).map(Number), spent.today);
  const head = el("div", { className: "time-head" }, spans, el("div", { className: "steps" }, step(BACKWARD, "Earlier", 1, from <= oldest), el("span", { role: "status", textContent: when }), step(ONWARD, "Later", -1, back === 0)));
  const other = now.ms - before.ms, than = { day: back ? "than the day before" : "than yesterday", week: "than the 7 days before", month: "than the 30 days before" }[span];
  const change = !before.ms ? "" : Math.abs(other) < 60000 ? tr("As long as before") : tr(other > 0 ? "{0} more {1~}" : "{0} less {1~}", long(Math.abs(other)), than);
  const total = el("div", { className: "total" }, el("strong", { textContent: long(now.ms) }), el("span", { textContent: change }));
  if (!now.ms) return [head, total, el("div", { className: "empty small" }, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE823" }), el("p", { textContent: tr("Nothing was counted here yet. Time counts only while a page is in front of you.") }))];
  const facts = el("div", { className: "facts" }, ...[...kinds.map(([kind, label]) => [kind, label, now[kind]]), ...(span === "day" ? [] : [["", "On an average day", now.ms / Math.max(1, now.days)]])].map(([kind, label, ms]) =>
    el("div", {}, el("span", {}, ...(kind ? [el("i", { className: kind })] : []), tr(label)), el("b", { textContent: long(ms) }))));
  const chart = span === "day"
    ? columns(now.hours.map((ms, h) => { const at = new Date(2000, 0, 1, h).toLocaleTimeString(LOCALE, { hour: "numeric" }); return { name: h % 6 ? "" : at, title: at, parts: [["plain", ms]], rows: [["", tr("Looked at"), long(ms)]] }; }))
    : columns(Array.from({ length: size }, (_, i) => { const d = from + i, one = sum(d, d); return { name: span === "week" ? dateOf(d, { weekday: "short" }) : i % 5 ? "" : dateOf(d, { day: "numeric", month: "numeric" }), title: dateOf(d, { weekday: "long", day: "numeric", month: "long" }), now: d === spent.today,
      parts: kinds.map(([kind]) => [kind, one[kind]]), rows: [...kinds.filter(([kind]) => one[kind] > 0).map(([kind, label]) => [kind, tr(label), long(one[kind])]), ["", tr("In all"), long(one.ms)]], does: () => { span = "day"; back = spent.today - d; drawTime(); } }; }));
  return [head, total, facts, chart, el("h2", { textContent: tr("Most used sites") }), siteList(now), ...openTabs()];
}
function siteList(now) {
  const all = Object.entries(now.sites).sort((a, b) => b[1] - a[1]), most = all[0]?.[1] || 1, rows = el("div", { className: "card used" });
  const fill = n => rows.replaceChildren(...all.slice(0, n).map(([site, ms]) => {
    const fun = spent.fun.includes(site), bar = el("div", { className: "used-bar" }, el("i", { className: fun ? "fun" : "rest" }));
    bar.firstChild.style.width = `${Math.max(1, ms / most * 100)}%`;
    const kind = button(tr(fun ? "For fun" : "Not for fun"), () => askTime("fun", { site, on: !fun }), "kind"), limit = small("\uE823", tr("Limit for {0}", site), () => { timeQuery = site; openTime("limits"); document.querySelector(".limit-new select")?.focus(); });
    kind.title = tr("Press to change what this site is for");
    kind.ariaPressed = String(fun);
    const node = el("div", { className: "used-row" }, siteFace(site), el("div", { className: "words" }, el("b", { dir: "ltr", textContent: site }), bar), el("span", { className: "ms", textContent: long(ms) }), kind, limit);
    node.dataset.site = site;
    return node;
  }), ...(all.length > n ? [button(tr("Show all {0}", all.length), () => fill(all.length), "more")] : []));
  fill(8);
  return rows;
}
function openTabs() {
  const tabs = spent.tabs.toSorted((a, b) => b.ms - a.ms).slice(0, 12);
  if (!tabs.length) return [];
  return [el("h2", { textContent: tr("Tabs that are open now") }), el("div", { className: "card used" }, ...tabs.map(t => {
    const name = el("b", { dir: "auto", textContent: t.title }), go = t.here ? button("", () => send("select_tab", { id: t.id }), "words") : el("div", { className: "words" });
    go.append(name);
    return el("div", { className: "used-row" }, el("span", { className: "face" }, t.icon ? el("img", { src: t.icon, alt: "" }) : nameIn(t.title)), go, el("span", { className: "ms", textContent: long(t.ms) }));
  }))];
}

// Limits

const lengths = [15, 30, 45, 60, 90, 120, 180, 240, 360];
const lengthList = (value, change, label) => { const node = pickOne(label, [...new Set([...lengths, value])].sort((a, b) => a - b).map(m => [m, tr("{0} a day", long(m * 60000))]), v => change(Number(v))); node.value = value; return node; };
function siteForm(add, extra = []) {
  const box = el("input", { className: "box", value: timeQuery, placeholder: tr("Address of a site"), ariaLabel: tr("Address of a site"), autocomplete: "off", spellcheck: false, dir: "ltr" });
  timeQuery = "";
  const form = el("form", { className: "limit-new" }, box, ...extra, el("button", { type: "submit", className: "primary", textContent: tr("Add") }));
  form.onsubmit = e => { e.preventDefault(); if (box.value.trim()) add(box.value.trim()); else box.focus(); };
  return form;
}
function timeLimits() {
  const today = sum(spent.today, spent.today), all = Object.entries(spent.limits), used = site => Object.entries(today.sites).filter(([s]) => s === site || s.endsWith("." + site)).reduce((n, [, ms]) => n + ms, 0);
  let minutes = 60;
  return [el("p", { textContent: tr("When a site has had its time for the day, Dust covers it. You can still give it more.") }), state.settings.count_time ? "" : el("p", { className: "warn", textContent: tr("Limits wait while screen time is off.") }),
    siteForm(site => askTime("limit", { site, minutes }), [lengthList(minutes, m => { minutes = m; }, tr("Time a day"))]),
    all.length ? el("div", { className: "card used" }, ...all.map(([site, m]) => {
      const ms = used(site), bar = el("div", { className: "used-bar" }, el("i", { className: ms >= m * 60000 ? "full" : "plain" }));
      bar.firstChild.style.width = `${Math.min(100, ms / (m * 60000) * 100)}%`;
      const node = el("div", { className: "used-row" }, siteFace(site), el("div", { className: "words" }, el("b", { dir: "ltr", textContent: site }), bar, el("small", { textContent: tr("{0} of {1} today", long(ms), long(m * 60000)) })), lengthList(m, minutes => askTime("limit", { site, minutes }), tr("Limit for {0}", site)), small("\uE74D", tr("Delete"), () => askTime("limit", { site, minutes: 0 })));
      node.dataset.site = site;
      return node;
    })) : nothing("\uE823", tr("No limits yet."))];
}
views.enough = () => {
  const { site, minutes } = state.enough ?? { site: state.host, minutes: 0 };
  const more = minutes => () => { if (performance.now() - viewSince > SETTLE_MS) askTime("more", { site, minutes }); };
  return el("section", { className: "sheet start enough" }, el("span", { className: "icon", ariaHidden: "true", textContent: "\uE823" }), el("h1", { textContent: tr("That's enough of {0} for today", site) }),
    el("p", { textContent: tr("You wanted at most {0} a day there. It opens again tomorrow.", long(minutes * 60000)) }),
    el("div", { className: "actions" }, button(tr("Close tab"), () => send("close_tab", { id: state.active }), "primary"), button(tr("15 more minutes"), more(15)), button(tr("Open it for the rest of today"), more(1440)), button(tr("Change the limit"), () => { timeAt = "limits"; send("show_view", { name: "time" }); })));
};

// Focus

function timeFocus() {
  const s = state.settings, days = Array.from({ length: 7 }, (_, i) => spent.today - 6 + i), of = d => spent.days[d] ?? { focus: 0, rounds: 0 };
  const week = days.reduce((n, d) => n + of(d).focus, 0), rounds = days.reduce((n, d) => n + of(d).rounds, 0);
  let row = 0;
  for (let d = of(spent.today).focus >= 60000 ? spent.today : spent.today - 1; of(d).focus >= 60000; d--) row++;
  const facts = el("div", { className: "facts" }, ...[[tr("Today"), long(of(spent.today).focus)], [tr("Last 7 days"), long(week)], [tr("Finished rounds"), rounds], [tr("Days in a row"), row]].map(([label, value]) => el("div", {}, el("span", { textContent: label }), el("b", { textContent: value }))));
  const chart = columns(days.map(d => ({ name: dateOf(d, { weekday: "short" }), title: dateOf(d, { weekday: "long", day: "numeric", month: "long" }), now: d === spent.today, parts: [["focus", of(d).focus]], rows: [["", tr("Focus"), long(of(d).focus)], ["", tr("Finished rounds"), of(d).rounds]] })));
  const listOf = (title, text, sites, open) => {
    const form = siteForm(site => askTime("in_focus", { site, open, on: true }));
    form.dataset.list = open ? "open" : "closed";
    return [el("h2", { textContent: tr(title) }), el("p", { textContent: tr(text) }), form,
      el("div", { className: "chips" }, ...sites.map(site => { const b = button("", () => askTime("in_focus", { site, open, on: false }), "rule"); b.append(site, el("span", { className: "icon", textContent: "\uE711" })); b.title = b.ariaLabel = tr("Take away {0}", site); return b; }))];
  };
  follows = [];
  return [facts, chart, el("div", { className: "actions" }, button(state.focus ? tr("You are focusing now") : tr("Start a focus session"), () => send("shortcut", { name: "focus_mode" }), "primary")),
    listOf("Closed during focus", "Dust asks before one of these opens.", spent.closed, false), listOf("Always open during focus", "These open without a question, also when you stay on one site.", spent.open, true),
    el("h2", { textContent: tr("Breaks and quiet") }), el("div", { className: "card options" },
      option(tr("Length of a break"), tr("Every fourth break is three times as long."), list([[3, tr("{0} minutes", 3)], [5, tr("{0} minutes", 5)], [10, tr("{0} minutes", 10)], [15, tr("{0} minutes", 15)]], s => s.focus_rest, v => choose("focus_rest", Number(v)))),
      option(tr("Tell me when a round or a break is over"), tr("With a card in the corner of the screen."), onOff(tr("Tell me when a round or a break is over"), s => s.focus_tell, on => choose("focus_tell", on))),
      option(tr("Put buttons and bookmarks away"), tr("Only the address and the menu stay during a session."), onOff(tr("Put buttons and bookmarks away"), s => s.focus_plain, on => choose("focus_plain", on))))];
}

function timeSettings() {
  follows = [];
  return [el("div", { className: "card options" },
    option(tr("Count screen time"), tr("Only pages in front of you count, not tabs behind them, and not while you are away. Private windows never count."), onOff(tr("Count screen time"), s => s.count_time, on => { choose("count_time", on); setTimeout(() => askTime("show"), 60); })),
    option(tr("Delete everything that was counted"), tr("Limits and lists of sites stay."), button(tr("Delete"), () => askTime("forget")))),
  el("p", { textContent: tr("All of this stays in this profile on this computer, for 100 days. Nothing is sent anywhere.") })];
}
