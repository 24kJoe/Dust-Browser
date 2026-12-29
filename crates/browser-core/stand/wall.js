// Sites that notice a blocker cover the page, put a few words in its place or send it elsewhere. They ask to switch the blocker off, or pretend that
// something ended. That is undone here. What asks for money or a name stays, and so does an end that nothing speaks against.
// `hurt` says whether advertisements were really stopped on this page, and `wonder` is called when that begins to matter.
// One kind of detector writes its own scripts into attributes and then throws the whole page away. No honest page writes such long ones there.
const shields = hide => {
  const own = Element.prototype.setAttribute, named = /error-report\.com|adShieldError|(?:html|content|css|img)-load(?:er)?\.(?:com|cc)/, coded = /new Promise|;await new|:\[?window|&&window,|void 0\]|void 0\|\|window|,window[,\]]|\)\.join\(String\.fromCharCode/;
  const bad = (name, value) => typeof value === "string" && value.length > 300 && (named.test(value) || value.length > 1500 && /^on/i.test(name) && coded.test(value));
  const now = new Proxy(own, { apply: (f, self, args) => Reflect.apply(f, self, bad(args[0], args[1]) ? [args[0], ""] : args) });
  Element.prototype.setAttribute = hide(now, own);
  // The same where the page brings it along. A script that has arrived tells so later, so it is in time.
  const eye = new MutationObserver(list => { for (const m of list) for (const n of m.addedNodes) if (n.nodeName === "SCRIPT") for (const name of ["onload", "onerror"]) if (bad(name, n.getAttribute(name))) n.removeAttribute(name); });
  eye.observe(document, { childList: true, subtree: true });
  addEventListener("load", () => setTimeout(() => eye.disconnect(), 10000), { once: true });
};
// Words by which such a demand is known, and those of an honest door.
const blocker = /ad[\s-]?block|ublock|adguard|(?:مانع|حاجب|حظر|مانعات)\s*(?:ال)?[إا]?علان|bloqueador(?:es)? de (?:anuncios|publicidad)|bloqueur de pub|werbeblocker|blocco (?:degli )?annunci|блокировщик/i;
const demand = /disabl|turn(?:ed|ing)? off|deactivat|detect|whitelist|allow ads|pause|remove|switch off|عط[ّ]?ل|تعطيل|[إا]يقاف|[أا]وقف|[إا]غلاق|اكتش|desactiv|deshabilit|détect|désactiv|deaktivier|disattiv|отключ/i;
const paid = /subscri|sign[\s-]?in|log[\s-]?(?:ged )?(?:in|out)|password|اشترك|اشتراك|تسجيل\s+(?:ال)?(?:دخول|خروج)|سجل\s+(?:ال)?دخول|كلمة (?:المرور|السر)|suscr|abonn|iniciar? sesi|contraseña/i;
const walls = (hurt, wonder = () => {}) => {
  const ended = /(?:session|stream|playback)\s+(?:has\s+|is\s+|was\s+)?(?:been\s+)?(?:ended|expired|over(?!\s+\d)|terminated|timed?[\s-]?out|closed|interrupted)|(?:[إا]?نتهت|انقضت)\s+(?:صلاحي[ةه]\s+|مد[ةه]\s+)?(?:هذه\s+)?(?:ال)?جلس[ةه]|(?:[إا]نهاء|[إا]نتهاء)\s+(?:صلاحي[ةه]\s+)?(?:هذه\s+)?الجلس[ةه]|الجلس[ةه]\s+(?:منتهي[ةه]|[إا]?نتهت)|sesi[oó]n\s+(?:ha\s+)?(?:terminad|expirad|caducad|finalizad)|(?:dev(?:eloper)?\s?tools?|أدوات المطور\S*)\s+(?:\S+\s+)?(?:detect|open|مفتوح)/i;
  const start = performance.now();
  // Not there yet when a script runs before the page.
  let root = document.documentElement;
  const words = n => (n.innerText ?? n.textContent ?? "").trim() || [...n.shadowRoot?.children ?? []].filter(c => !/^(STYLE|SCRIPT)$/.test(c.tagName)).map(c => c.innerText ?? "").join(" ").trim();
  const films = from => [...from.querySelectorAll("video, iframe")].filter(n => n.tagName === "VIDEO" || n.allowFullscreen || /fullscreen/.test(n.allow));
  // A film, large enough to be what the page is for.
  const film = () => films(document).some(n => n.clientWidth >= 280 && n.clientHeight >= 150);
  // Whether these words, on what covers or replaces the page, are of that kind.
  const trick = (said, filmed) => {
    if (!said || said.length > 2500 || paid.test(said)) return false;
    if (blocker.test(said) && demand.test(said)) return true;
    if (said.length > 400 || !filmed() || !ended.test(said)) return false;
    wonder();
    return hurt();
  };
  const style = (n, name, value) => n.style.setProperty(name, value, "important");
  const fixed = n => { const s = getComputedStyle(n); return s.position === "fixed" || s.position === "absolute" && Number(s.zIndex) > 99; };

  let count = 0, timer = 0;
  const free = () => {
    for (const n of [root, document.body]) { const s = getComputedStyle(n); if (/hidden|clip/.test(s.overflowY)) style(n, "overflow", "auto"); if (s.position === "fixed") style(n, "position", "static"); }
    // What lay behind it is often blurred, or takes no presses.
    for (const n of [root, document.body, ...document.body.children, ...document.querySelectorAll("main, article")]) { const s = getComputedStyle(n); if (/blur\(/.test(s.filter)) style(n, "filter", "none"); if (n.inert) n.inert = false; if (s.pointerEvents === "none" && n.offsetHeight > innerHeight) style(n, "pointer-events", "auto"); }
  };
  const look = () => {
    timer = 0;
    if (count > 60 || !document.body) return;
    for (const [x, y] of [[.5, .5], [.5, .3], [.5, .12]]) {
      let found = null;
      for (let n = document.elementFromPoint(innerWidth * x, innerHeight * y); n && n !== document.body && n !== root; n = n.parentElement) if (fixed(n)) found = n;
      if (!found || found.textContent.length > 8000 || found.querySelector("video, input[type=password], input[type=email]") || !trick(words(found), film)) continue;
      count++;
      // One that the browser holds above the page keeps everything else from being pressed until it is closed.
      try { if (found.matches("dialog:modal")) found.close(); else if (found.matches(":popover-open")) found.hidePopover(); } catch {}
      style(found, "display", "none");
      // The dark sheet behind it.
      for (let i = 0; i < 4; i++) { const n = document.elementFromPoint(innerWidth * x, innerHeight * y); if (!n || n === document.body || !fixed(n) || n.innerText?.trim() || n.querySelector("video, iframe, img") || n.offsetWidth < innerWidth * .9 || n.offsetHeight < innerHeight * .9) break; style(n, "display", "none"); }
      free();
      return void soon();
    }
  };
  const soon = () => { timer ||= setTimeout(look, performance.now() - start < 30000 ? 350 : 1500); };

  // The page thrown away for a few words. Its parts still exist, and go back to where they were.
  let taken = [], back = 0, playing = null;
  document.addEventListener("timeupdate", e => { if (!e.target.paused) playing = { film: e.target, at: performance.now() }; }, true);
  const restore = list => {
    const now = performance.now(), body = document.body;
    taken = taken.filter(t => now - t.at < 3000);
    for (const m of list) for (const n of m.removedNodes) if (n.nodeType === 1 && !/^(HEAD|SCRIPT|STYLE|LINK)$/.test(n.tagName)) taken.push({ n, at: now, body: n.tagName === "BODY" });
    if (!taken.length || !body || back > 5) return;
    const gone = taken.filter(t => !t.n.isConnected).map(t => t.n), had = gone.filter(n => films(n).length || n.matches("video, iframe") || n.textContent.length > 600);
    if (!had.length || !trick(words(body), () => had.some(n => films(n).length || n.matches("video")))) return;
    back++; taken = [];
    const whole = had.find(n => n.tagName === "BODY");
    if (whole) body.replaceWith(whole); else body.replaceChildren(...gone);
    free();
    if (playing && now - playing.at < 3000 && playing.film.isConnected) playing.film.play().catch(() => {});
    eye.takeRecords(); watch();
  };
  const eye = new MutationObserver(restore), watch = () => { eye.observe(root, { childList: true }); if (document.body) eye.observe(document.body, { childList: true }); };

  // Sent away by a script, without anybody having pressed anything: to a page about blockers, or from a film to nothing.
  let pressed = -1e9;
  addEventListener("pointerdown", e => { if (e.isTrusted) pressed = performance.now(); }, true);
  const about = /(?:^|[/_.?=&-])(?:ad-?block(?:er)?(?:[_-]?(?:detect(?:ed|ion)?|warning|notice|enabled|on))?|(?:disable|no|stop)-?ad-?block(?:er)?|dev-?tools?(?:[_-]?detect(?:ed)?)?)(?:$|[/_.?=&#-])/i, over = /(?:^|[/_.?=&-])session[_-]?(?:expired?|ended?|over|timeout|closed)(?:$|[/_.?=&#-])/i;
  globalThis.navigation?.addEventListener("navigate", e => {
    if (!e.cancelable || e.userInitiated || e.hashChange || e.downloadRequest || e.destination.sameDocument || !/^(push|replace)$/.test(e.navigationType)) return;
    let to; try { to = new URL(e.destination.url); } catch { return; }
    const filmed = film(), way = to.pathname + to.search;
    if (performance.now() - pressed < 1500 && !filmed) return;
    if (about.test(way) || filmed && hurt() && (over.test(way) || to.href === "about:blank")) e.preventDefault();
  });

  // A page that moves something changes its style all the time, and each change would be told. So after the first half minute only new parts count,
  // and what is done to the page as a whole, as such a demand does to stop it from being scrolled.
  const begin = () => {
    root = document.documentElement; soon(); watch();
    const seen = new MutationObserver(soon), marks = { attributes: true, attributeFilter: ["style", "class", "open"] };
    seen.observe(root, { childList: true, subtree: true, ...marks });
    setTimeout(() => { seen.disconnect(); seen.observe(root, { childList: true, subtree: true }); const whole = new MutationObserver(soon); for (const n of [root, document.body]) if (n) whole.observe(n, marks); }, 30000);
    for (const after of [100, 800, 2500, 7000, 20000, 60000]) setTimeout(() => { if (!hurt() && film()) wonder(); }, after);
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", begin, { once: true }); else begin();
  return () => { restore([]); soon(); };
};
// Notices a page that blocking has broken, and says so once: it stays empty (Dust itself knows whether anything was stopped), its film has an error, or nothing is left but the demand.
// Whoever has begun to use the page would lose what they did, so from then on nothing is said.
const broken = say => {
  let used = false, last = "", done = false;
  for (const n of ["pointerdown", "keydown"]) addEventListener(n, e => { if (e.isTrusted) used = true; }, { capture: true, passive: true });
  const seen = n => { const r = n.getBoundingClientRect(); return r.width > 40 && r.height > 40 && getComputedStyle(n).visibility !== "hidden"; };
  const state = () => {
    const body = document.body;
    if (!body) return "";
    const said = body.innerText.trim();
    if (said && said.length < 1500 && blocker.test(said) && demand.test(said) && !paid.test(said)) return "wall";
    if ([...document.querySelectorAll("video")].some(v => v.error && v.clientWidth >= 280)) return "film";
    return said.length < 20 && document.querySelector("script") && ![...document.querySelectorAll("img, video, canvas, iframe, svg, input, embed, object")].some(seen) && ![...document.querySelectorAll("*")].some(n => n.shadowRoot) ? "empty" : "";
  };
  // Twice in a row, as many pages take a moment.
  const look = () => { if (used || done) return; const now = state(); if (now && now === last) { done = true; say(now); } last = now; };
  const start = () => { for (const after of [3000, 6000, 9000, 14000, 20000]) setTimeout(look, after); };
  if (document.readyState === "complete") start(); else addEventListener("load", start, { once: true });
};
