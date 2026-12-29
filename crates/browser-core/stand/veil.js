// Runs in every page and player where Dust stops advertisements, before anything of theirs. Players put something invisible over the film, or take the
// first presses for themselves, to open windows. Dust stops the windows; this lets the press go on to what the person meant.
const veil = (() => {
  if (!/^https?:$/.test(location.protocol)) return;
  const { apply } = Reflect, wait = setTimeout, now = performance.now.bind(performance), find = document.elementFromPoint.bind(document), all = document.elementsFromPoint.bind(document);
  const site = h => h.split(".").slice(-2).join("."), away = url => { try { const u = new URL(url, location.href); return !/^https?:$/.test(u.protocol) || site(u.hostname) !== site(location.hostname); } catch { return true; } };
  const inside = window !== top;
  const press_on = HTMLElement.prototype.click;
  let press = null, played = 0;
  // Large, see-through and with nothing in it.
  const empty = n => {
    if (!(n instanceof HTMLElement) || n === document.body || n === document.documentElement || /^(VIDEO|AUDIO|IFRAME|OBJECT|EMBED|CANVAS|IMG|BUTTON|INPUT)$/.test(n.tagName)) return false;
    if (n.childElementCount > 2 || n.textContent.trim() || n.querySelector("img,svg,video,canvas,iframe,button,input")) return false;
    const s = getComputedStyle(n), r = n.getBoundingClientRect();
    if (!/fixed|absolute/.test(s.position) || r.width * r.height < 20000) return false;
    return Number(s.opacity) < .05 || s.backgroundImage === "none" && /^(transparent|rgba\(.*, 0(\.0\d*)?\))$/.test(s.backgroundColor) || /^url\("data:image\/gif/.test(s.backgroundImage);
  };
  const aside = n => n.style.setProperty("pointer-events", "none", "important");
  const film = () => [...document.querySelectorAll("video")].some(v => !v.paused && !v.ended);
  // "btn-play" and "playerBox", but not "display" or "playlist".
  const plays = n => /(?:^|[\s_-]|[a-z](?=P))[Pp]lay(?:er|button|btn)?(?![a-z])|jw-|jwplayer|vjs-|video-js|plyr/.test(`${n.className?.baseVal ?? n.className} ${n.id}`);
  // Whether a player is under this point. Links that cover a card in a list are nobody's trick.
  const near = (x, y) => all(x, y).some(n => /^(VIDEO|IFRAME)$/.test(n.tagName) || n !== document.body && plays(n));
  // A link or button that can be seen: its window is wanted, or at least worth a question.
  const meant = n => { const b = n?.closest?.("a[href], button, input, select, label, [role=button], [role=link], [role=menuitem], [onclick]"); return b && !empty(b) && !plays(b) && (b.innerText?.trim() || b.querySelector("img,svg")); };
  const active = () => press && now() - press.at < 1500 ? press : null;
  // Whether a window that a script asks for now is one that players open behind a press.
  const sneaks = url => { const p = active(); return !!p && (!url || away(url)) && (inside && away(document.referrer || location.href) || !meant(p.target)); };

  const dummy = () => {
    const nothing = () => {}, o = { closed: false, opener: null, name: "", length: 0 };
    for (const k of ["focus", "blur", "moveTo", "moveBy", "resizeTo", "resizeBy", "postMessage", "addEventListener", "removeEventListener", "print", "stop"]) o[k] = nothing;
    o.document = { write: nothing, writeln: nothing, open: nothing, close: nothing, title: "", body: { innerHTML: "", appendChild: nothing }, createElement: document.createElement.bind(document), location: {} };
    o.location = { href: "about:blank", replace: nothing, assign: nothing, reload: nothing, toString: () => "about:blank" };
    o.close = () => { o.closed = true; };
    return o.window = o.self = o.top = o.parent = o;
  };
  // Whoever asks what a function looks like hears of the engine's own.
  const known = new WeakMap;
  const hide = (now, f) => { known.set(now, f); return now; };
  Function.prototype.toString = hide(new Proxy(Function.prototype.toString, { apply: (f, self, args) => Reflect.apply(f, known.get(self) ?? self, args) }), Function.prototype.toString);
  const wrap = (on, name, instead) => { const f = on[name]; if (typeof f === "function") on[name] = hide(new Proxy(f, { apply: (f, self, args) => instead(f, self, args) }), f); };
  const refused = [];
  wrap(window, "open", (f, self, args) => {
    // The lists know that this site opens nothing else.
    if (refused.some(bad => bad(args))) { if (active()) press.popped++; return dummy(); }
    const bad = sneaks(args[0]);
    if (!bad) return apply(f, self, args);
    press.popped++;
    // Dust hears of the first one, and decides about it. The rest of the same press only gets an answer that satisfies it.
    if (press.popped > 1 || press.own) return dummy();
    let w = null;
    try { w = apply(f, self, args); } catch {}
    // One that did open was wanted.
    try { if (!w || w.closed) return dummy(); } catch {}
    press.done = true;
    return w;
  });
  // The same by a link that a script makes and presses itself.
  const linked = n => n instanceof HTMLAnchorElement && n.href && /^(_blank|_new)$|^[^_]/.test(n.target) && sneaks(n.href) && n !== press.target;
  wrap(HTMLElement.prototype, "click", (f, self, args) => { if (linked(self)) { press.popped++; if (press.popped > 1 || press.own) return; } return apply(f, self, args); });
  wrap(EventTarget.prototype, "dispatchEvent", (f, self, args) => { if (args[0]?.type === "click" && linked(self)) { press.popped++; if (press.popped > 1 || press.own) return true; } return apply(f, self, args); });

  document.addEventListener("play", () => { played = now(); }, true);
  const again = p => {
    if (p.done || played >= p.at || film()) return;
    const covered = p.target.isConnected && empty(p.target);
    if (covered) aside(p.target);
    // A press that arrived where it was meant to has done its work already.
    else if (p.target.isConnected && !p.held) return;
    if (!p.popped || !near(p.x, p.y) || p.turns++ > 8) return;
    const to = find(p.x, p.y);
    if (!to || /^(IFRAME|HTML|BODY)$/.test(to.tagName) || to.closest("a[href]") && away(to.closest("a[href]").href)) return;
    p.popped = 0; p.own = true; p.target = to; p.held = true; p.at = now();
    const about = { bubbles: true, cancelable: true, composed: true, view: window, detail: 1, clientX: p.x, clientY: p.y, button: 0 };
    for (const [Kind, name, down] of [[PointerEvent, "pointerdown", 1], [MouseEvent, "mousedown", 1], [PointerEvent, "pointerup", 0], [MouseEvent, "mouseup", 0], [MouseEvent, "click", 0]]) to.dispatchEvent(new Kind(name, { ...about, buttons: down, ...(Kind === PointerEvent ? { pointerId: 1, pointerType: "mouse", isPrimary: true } : {}) }));
    if (p.popped) wait(() => again(p), 40);
  };
  // A press that was held back and then did nothing at all was meant for the link after everything.
  const mend = (p, link) => {
    const parts = () => document.querySelectorAll("video, iframe").length, before = parts();
    let stirred = false;
    const eye = new MutationObserver(list => { if (list.some(m => [...m.addedNodes].some(n => n instanceof HTMLElement && n.offsetWidth * n.offsetHeight > 20000))) stirred = true; });
    wait(() => eye.observe(document.documentElement, { childList: true, subtree: true }), 0);
    wait(() => { eye.disconnect(); if (press !== p || stirred || parts() !== before || played >= p.at || film() || !link.isConnected) return; link.style.removeProperty("pointer-events"); p.done = true; apply(press_on, link, []); }, 1100);
  };
  addEventListener("pointerdown", e => {
    if (!e.isTrusted || e.button) return;
    press = { at: now(), x: e.clientX, y: e.clientY, target: e.composedPath()[0], popped: 0, turns: 0, held: true, own: false };
  }, true);
  addEventListener("click", e => {
    const p = press;
    if (!p) return;
    if (!e.isTrusted) { if (p.own) p.held = true; return; }
    p.at = now(); p.held = true;
    // Something see-through that is a link itself.
    const link = p.target?.closest?.("a[href]");
    if (link && !p.done && empty(link) && away(link.href) && near(p.x, p.y)) {
      // Some sites only draw a player, and this link is the way to the real one. An advertisement opens beside the page, so that the page is not lost.
      const real = all(p.x, p.y).some(n => /^(VIDEO|IFRAME)$/.test(n.tagName)), beside = link.target && !/^_(self|top|parent)$/i.test(link.target);
      if (!real && !beside) return;
      e.preventDefault(); p.popped++; p.target = link;
      if (!real) mend(p, link);
    }
    wait(() => { if (p.popped) again(p); }, 60);
  }, true);
  // Heard only when nothing on the way held the press back.
  addEventListener("click", e => { if (press && !e.defaultPrevented) press.held = false; });

  // What lies over a player of another site takes the first press for itself, and the player never hears of it.
  let looked = 0;
  addEventListener("pointermove", e => {
    if (now() - looked < 120) return;
    looked = now();
    const pile = all(e.clientX, e.clientY), at = pile.findIndex(n => n.tagName === "IFRAME");
    if (at < 1 || !(pile[at].allowFullscreen || /fullscreen/.test(pile[at].allow))) return;
    const frame = pile[at].getBoundingClientRect();
    for (const n of pile.slice(0, at)) { const r = n.getBoundingClientRect(); if (empty(n) && r.width >= frame.width * .7 && r.height >= frame.height * .6) aside(n); }
  }, { capture: true, passive: true });
  return { refuse: bad => refused.push(bad), hide };
})();
