// The languages of the interface. LANG and WORDS stand above this in the file as it is served: the chosen language, and its word for every English one.
const RTL = LANG === "ar", LOCALE = { ar: "ar-EG-u-nu-latn", es: "es" }[LANG];
/** In Arabic everything runs from right to left. Places in a row are then counted from the right edge, so the rest of the code needs to know nothing of it. */
const WAY = RTL ? -1 : 1;
const along = x => RTL ? innerWidth - x : x;
const startOf = node => { const r = node.getBoundingClientRect(); return RTL ? innerWidth - r.right : r.left; };
/** An address keeps its own order, also after Arabic words. */
const address = url => RTL ? `\u2066${url}\u2069` : url;
/** A picture that points somewhere points the other way. */
const [ONWARD, BACKWARD] = RTL ? ["\uE76B", "\uE76C"] : ["\uE76C", "\uE76B"];

/** The text in the chosen language. Values take the place of {0} and {1}; those marked {0~} are translated too. The keys in brackets at the end stay. */
function tr(text, ...values) {
  const has = key => Object.hasOwn(WORDS, key), keys = / \([^()]+\)$/.exec(text);
  let found = has(text) ? WORDS[text] : keys && has(text.slice(0, keys.index)) ? WORDS[text.slice(0, keys.index)] + keys[0] : text;
  // Some words change with their number: a few, more, and two.
  const forms = found.split("^");
  if (forms.length > 1) { const n = Number(values[0]), last = n % 100; found = n === 2 && forms[2] || forms[last >= 3 && last <= 10 ? 0 : 1]; }
  // A name in other letters must not pull the words around it to its side.
  const alone = value => RTL && /[a-z]/i.test(value) ? `\u2068${value}\u2069` : value;
  return found.replace(/\{(\d)(~?)\}/g, (_, at, also) => also ? tr(String(values[at])) : alone(values[at]));
}
// A mistake in a page of Dust's own, or a long pause of it, is noted with its place in the code and nothing else.
{
  const tell = (place, ms) => chrome.webview?.postMessage({ cmd: "problem", place, ms }), file = address => String(address ?? "").split(/[?#]/)[0].split("/").pop() || "page";
  addEventListener("error", e => { if (e.error || e.lineno) tell(`${file(e.filename)}:${e.lineno}:${e.colno}:${e.error?.name ?? "Error"}`, null); });
  addEventListener("unhandledrejection", e => { const at = /([\w.-]+\.js):(\d+):(\d+)/.exec(e.reason?.stack ?? ""); if (at) tell(`${at[0]}:${e.reason.name}`, null); });
  let shownAt = performance.now();
  addEventListener("visibilitychange", () => { shownAt = performance.now(); });
  new PerformanceObserver(list => { for (const task of list.getEntries()) if (task.duration >= 1500 && !document.hidden && task.startTime > shownAt) tell(`${document.body.id || document.title || "page"}`, Math.round(task.duration)); }).observe({ type: "longtask" });
}
document.documentElement.lang = LANG;
document.documentElement.dir = RTL ? "rtl" : "ltr";
if (LANG !== "en") {
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) if (walk.currentNode.data.trim()) walk.currentNode.data = tr(walk.currentNode.data);
  for (const name of ["title", "aria-label", "placeholder"]) for (const node of document.querySelectorAll(`[${name}]`)) node.setAttribute(name, tr(node.getAttribute(name)));
}
