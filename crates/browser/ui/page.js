// Runs in every page, in a world of its own: the page's scripts can neither see nor call it. It hides advertisements,
// says what was pressed, and notices when someone signs in. Only trusted events count, as a page can make up all others.
(() => {
  if (!/^https?:$/.test(location.protocol)) return;
  // The way to speak comes a moment after the page. Until then, words wait.
  const unsaid = [];
  let tries = 0;
  const flush = () => {
    if (typeof dustTell !== "function") return void (++tries < 400 && setTimeout(flush, tries < 100 ? 10 : 100));
    for (const words of unsaid.splice(0)) dustTell(words);
  };
  const tell = (t, more = {}) => { unsaid.push(JSON.stringify({ t, ...more })); if (unsaid.length === 1 || typeof dustTell === "function") { tries = 0; flush(); } };
  const page = location.href.slice(0, 2000);

  // Hiding
  let sheet = null, css = "", known = new Set(), waiting = [], timer = 0;
  const look = () => {
    timer = 0;
    if (sheet && !document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    const classes = [], ids = [];
    const note = n => {
      if (n.id && typeof n.id === "string" && !known.has("#" + n.id)) { known.add("#" + n.id); ids.push(n.id); }
      for (const c of n.classList ?? []) if (!known.has(c)) { known.add(c); classes.push(c); }
    };
    for (const root of waiting.splice(0)) if (root.isConnected) { note(root); for (const n of root.querySelectorAll("[class],[id]")) note(n); }
    if ((classes.length || ids.length) && known.size < 20000) tell("names", { page, classes, ids });
  };
  const soon = () => { timer ||= setTimeout(look, 250); };
  globalThis.dustHide = (more, watch) => {
    sheet ??= new CSSStyleSheet();
    css += more;
    sheet.replaceSync(css);
    if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    if (!watch) return;
    const start = () => {
      waiting.push(document.documentElement);
      look();
      new MutationObserver(list => { for (const m of list) for (const n of m.addedNodes) if (n.nodeType === 1) waiting.push(n); if (waiting.length) soon(); }).observe(document.documentElement, { childList: true, subtree: true });
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start, { once: true }); else start();
  };
  tell("hello", { page });

  // Whether the page tells people to open the Run box of Windows and paste something there.
  let lures = false, asked = 0;
  const luring = () => {
    if (lures || Date.now() - asked < 1500) return lures;
    asked = Date.now();
    const text = (document.body?.textContent ?? "").slice(0, 200000);
    return lures = /(?:\bwin(?:dows)?(?:\s+(?:key|button|logo))?(?:\s+key)?|⊞|❖|🪟)["'”)\]\s]*(?:\+|&|and|و)?["'“(\[\s]*[RX]\b/i.test(text) && /\b(?:ctrl|control)["'”)\]\s]*\+?["'“(\[\s]*V\b/i.test(text);
  };

  // What was pressed. Something large and empty that lies over a page or a player is not a link that anybody meant.
  const press = e => {
    if (!e.isTrusted) return;
    const path = e.composedPath().filter(n => n instanceof Element);
    const link = path.find(n => n.matches("a[href], area[href]"));
    const cover = n => {
      const r = n.getBoundingClientRect();
      return r.width * r.height > innerWidth * innerHeight * .12 && !n.innerText?.trim() && !n.querySelector("img, svg, picture, video, canvas");
    };
    const player = path.some(n => n instanceof HTMLVideoElement) || (e.clientX !== undefined && document.elementsFromPoint(e.clientX, e.clientY).some(n => n instanceof HTMLVideoElement))
      || path.slice(0, 4).some(n => /\b(play|player|jw-|vjs-|plyr)/i.test(`${n.className?.baseVal ?? n.className} ${n.id}`));
    if (link && /^https?:/.test(link.href) && !link.getAttribute("href").startsWith("#") && !cover(link)) return tell("press", { link: link.href, on: "link", lures: luring() });
    const button = !player && path.find(n => n.matches("a, button, input, select, label, summary, [role=button], [role=link], [role=menuitem], [role=tab], [onclick]"));
    tell("press", { link: null, on: button && !cover(button) ? "button" : "elsewhere", lures: luring() });
  };
  addEventListener("pointerdown", press, true);
  addEventListener("keydown", e => { if (e.key === "Enter" || e.key === " ") press(e); }, true);

  // Signing in. Parts of a page that belong to another site are left alone.
  try { if (window !== top && top.location.origin !== location.origin) return; } catch { return; }
  const shows = n => n.checkVisibility?.({ visibilityProperty: true, opacityProperty: true }) !== false && n.getClientRects().length > 0;
  const secrets = (root = document) => [...root.querySelectorAll("input[type=password]")].filter(shows);
  const isName = n => n instanceof HTMLInputElement && /^(text|email|tel|)$/.test(n.getAttribute("type") ?? "");
  const nameFor = secret => {
    const all = [...(secret?.form ?? document).querySelectorAll("input")].filter(n => isName(n) && shows(n));
    return all.find(n => /username|email/.test(n.autocomplete)) ?? all.filter(n => !secret || n.compareDocumentPosition(secret) & Node.DOCUMENT_POSITION_FOLLOWING).at(-1);
  };
  let lastName = "", said = "", looking = 0;
  const calm = () => { if (!secrets().length) { clearInterval(looking); tell("calm"); } };
  const signIn = root => {
    const filled = secrets(root ?? document).filter(n => n.value);
    if (!filled.length) return;
    // Two or three boxes: a new password is being chosen, and the last one repeats it.
    const secret = filled.length > 1 ? filled[1] : filled[0], user = nameFor(filled[0])?.value.trim() || lastName, now = `${user}\n${secret.value}`;
    if (now === said) return;
    said = now;
    tell("login", { site: location.origin, user: user.slice(0, 200), secret: secret.value.slice(0, 500) });
    clearInterval(looking);
    let left = 40;
    looking = setInterval(() => { if (!left--) clearInterval(looking); else calm(); }, 400);
  };
  addEventListener("change", e => { if (isName(e.target) && /user|mail|login|phone/i.test(`${e.target.autocomplete} ${e.target.name} ${e.target.id} ${e.target.type}`)) lastName = e.target.value.trim(); }, true);
  addEventListener("submit", e => signIn(e.target), true);
  addEventListener("keydown", e => { if (e.isTrusted && e.key === "Enter" && e.target?.type === "password") signIn(e.target.form); }, true);
  addEventListener("click", e => { if (e.isTrusted && e.composedPath().some(n => n instanceof Element && n.matches("button, input[type=submit], [role=button]"))) signIn(); }, true);

  // Filling in, only after the person has chosen an account from Dust's own list.
  let field = null;
  const offer = n => {
    const secret = secrets(n.form ?? document)[0];
    if (!(n instanceof HTMLInputElement) || n.type !== "password" && !(isName(n) && (secret && nameFor(secret) === n || /username/.test(n.autocomplete)))) return;
    field = n;
    const r = n.getBoundingClientRect(), d = devicePixelRatio;
    const fresh = n.type === "password" && (n.autocomplete === "new-password" || n.autocomplete !== "current-password" && secrets(n.form ?? document).length > 1);
    tell("field", { fresh, site: location.origin, x: r.left * d, y: r.top * d, w: r.width * d, h: r.height * d });
  };
  const leave = () => { if (field) { field = null; tell("left"); } };
  addEventListener("focusin", e => { if (e.isTrusted && navigator.userActivation.hasBeenActive) offer(e.composedPath()[0]); }, true);
  addEventListener("click", e => { if (e.isTrusted && !field && e.composedPath()[0] === document.activeElement) offer(document.activeElement); }, true);
  addEventListener("focusout", leave, true);
  addEventListener("input", e => { if (e.isTrusted) leave(); }, true);
  addEventListener("scroll", leave, true);
  addEventListener("keydown", e => { if (e.isTrusted && field && e.key === "ArrowDown") { e.preventDefault(); tell("into"); } if (e.isTrusted && field && e.key === "Escape") leave(); }, true);
  const put = (n, value) => {
    if (!n || n.disabled || n.readOnly) return;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(n, value);
    n.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true }));
    n.dispatchEvent(new Event("change", { bubbles: true }));
  };
  globalThis.dustFill = (site, user, value) => {
    if (location.origin !== site) return;
    const at = document.activeElement, form = at?.form ?? document, secret = at?.type === "password" ? at : secrets(form)[0];
    if (user) put(nameFor(secret) ?? (isName(at) ? at : null), user);
    if (secret) put(secret, value);
    lastName = user;
    said = `${user}\n${value}`;
  };
  // A password that was just made up goes into the box and into the one that repeats it.
  globalThis.dustNew = (site, value) => {
    const at = document.activeElement;
    if (location.origin !== site || at?.type !== "password") return;
    for (const n of secrets(at.form ?? document)) if (n === at || n.autocomplete !== "current-password" && at.compareDocumentPosition(n) & Node.DOCUMENT_POSITION_FOLLOWING) put(n, value);
  };
  addEventListener("load", () => setTimeout(calm, 300), { once: true });
})();
