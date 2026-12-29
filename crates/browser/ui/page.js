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
    // Out of sight, or a point large: put there to see whether it goes away. Dust doesn't touch it.
    const bait = n => { if (n.childElementCount || !n.isConnected) return false; const r = n.getBoundingClientRect(); return r.width + r.height > 0 && (r.right + scrollX <= 0 || r.bottom + scrollY <= 0 || r.width <= 2 && r.height <= 2); };
    const note = n => {
      if ((n.id && !known.has("#" + n.id) || [...n.classList ?? []].some(c => !known.has(c))) && bait(n)) return;
      if (n.id && typeof n.id === "string" && !known.has("#" + n.id)) { known.add("#" + n.id); ids.push(n.id); }
      for (const c of n.classList ?? []) if (!known.has(c)) { known.add(c); classes.push(c); }
    };
    for (const root of waiting.splice(0)) if (root.isConnected) { note(root); for (const n of root.querySelectorAll("[class],[id]")) note(n); }
    if ((classes.length || ids.length) && known.size < 20000) tell("names", { page, classes, ids });
  };
  const soon = () => { timer ||= setTimeout(look, 250); };

  // Some sites cover everything with a demand to switch the blocker off. That goes away again, and the page can be scrolled. What asks for money or a name stays.
  const blocker = /ad[\s-]?block|ublock|(?:مانع|حاجب|حظر|مانعات)\s*(?:ال)?[إا]?علان|bloqueador(?:es)? de (?:anuncios|publicidad)|bloqueur de pub|werbeblocker|blocco (?:degli )?annunci|блокировщик/i;
  const demand = /disabl|turn(?:ed|ing)? off|deactivat|detect|whitelist|allow ads|pause|remove|switch off|عط[ّ]?ل|تعطيل|[إا]يقاف|[أا]وقف|[إا]غلاق|اكتش|desactiv|deshabilit|détect|désactiv|deaktivier|disattiv|отключ/i;
  const paid = /subscri|sign in|log ?in|password|اشترك|اشتراك|تسجيل الدخول|suscr|abonn/i;
  let walls = 0, wallTimer = 0;
  const fixed = n => { const s = getComputedStyle(n); return s.position === "fixed" || s.position === "absolute" && Number(s.zIndex) > 99; };
  const wall = () => {
    wallTimer = 0;
    if (walls > 20 || !document.body) return;
    for (const [x, y] of [[.5, .5], [.5, .3], [.5, .12]]) {
      let found = null;
      for (let n = document.elementFromPoint(innerWidth * x, innerHeight * y); n && n !== document.body && n !== document.documentElement; n = n.parentElement) if (fixed(n)) found = n;
      if (!found || found.textContent.length > 8000) continue;
      const said = found.innerText;
      if (said.length > 2500 || found.querySelector("video, input[type=password], input[type=email]") || !blocker.test(said) || !demand.test(said) || paid.test(said)) continue;
      walls++;
      found.style.setProperty("display", "none", "important");
      // The dark sheet behind it.
      for (let i = 0; i < 4; i++) { const n = document.elementFromPoint(innerWidth * x, innerHeight * y); if (!n || n === document.body || !fixed(n) || n.innerText?.trim() || n.querySelector("video, iframe, img") || n.offsetWidth < innerWidth * .9 || n.offsetHeight < innerHeight * .9) break; n.style.setProperty("display", "none", "important"); }
      for (const n of [document.documentElement, document.body]) { const s = getComputedStyle(n); if (/hidden|clip/.test(s.overflowY)) n.style.setProperty("overflow", "auto", "important"); if (s.position === "fixed") n.style.setProperty("position", "static", "important"); }
      return void wallSoon();
    }
  };
  const wallSoon = () => { wallTimer ||= setTimeout(wall, performance.now() < 30000 ? 350 : 1500); };
  // A page that moves something changes its style all the time, and each change would be told. So after the first half minute only new parts count,
  // and what is done to the page as a whole, as such a demand does to stop it from being scrolled.
  let guarding = false;
  const guardWalls = () => {
    if (guarding || window !== top) return;
    guarding = true;
    const start = () => { wallSoon(); const seen = new MutationObserver(wallSoon), marks = { attributes: true, attributeFilter: ["style", "class", "open"] }; seen.observe(document.documentElement, { childList: true, subtree: true, ...marks });
      setTimeout(() => { seen.disconnect(); seen.observe(document.documentElement, { childList: true, subtree: true }); const whole = new MutationObserver(wallSoon); for (const n of [document.documentElement, document.body]) if (n) whole.observe(n, marks); }, 30000); };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start, { once: true }); else start();
  };
  globalThis.dustHide = (more, watch) => {
    guardWalls();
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
  // One font for every site, if the person wants that. Code keeps its own, and so do signs, which are letters of a font too.
  globalThis.dustFont = name => {
    const letters = new CSSStyleSheet();
    letters.replaceSync(`:is(html, body, body *):not(code, code *, pre, pre *, kbd, samp, tt, svg *, math, math *, i, [role=img], [aria-hidden=true], [class*=icon i], [class*=icon i] *, [class*=symbol i], [class*=glyph i], [class*=emoji i], [class^=fa-], [class*=" fa-"]) { font-family: "${name}", "Segoe UI", sans-serif !important }`);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, letters];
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
  const secrets = (root = document) => [...root.querySelectorAll('input[type=password], input[autocomplete~="current-password"], input[autocomplete~="new-password"]')].filter(n => !n.disabled && shows(n));
  const isName = n => n instanceof HTMLInputElement && !n.disabled && !n.readOnly && /^(text|email|tel|number|)$/.test(n.type);
  const nameFor = secret => {
    const all = [...(secret?.form ?? document).querySelectorAll("input")].filter(n => isName(n) && !/password/.test(n.autocomplete) && shows(n));
    return all.find(n => /username|email/.test(n.autocomplete)) ?? all.find(n => /user|mail|login/i.test(`${n.name} ${n.id} ${n.type}`)) ?? all.filter(n => !secret || n.compareDocumentPosition(secret) & Node.DOCUMENT_POSITION_FOLLOWING).at(-1);
  };
  let lastName = "", said = "", looking = 0, calmSaid = false, watchForms = () => {};
  const calm = () => { if (!calmSaid && !secrets().length) { clearInterval(looking); calmSaid = true; tell("calm"); } };
  const signIn = root => {
    const filled = secrets(root ?? document).filter(n => n.value);
    if (!filled.length) {
      const name=nameFor(null);
      if (name?.value && /user|mail|login|phone|identifier/i.test(`${name.autocomplete} ${name.name} ${name.id} ${name.type}`)) tell("login_name",{site:location.origin,user:name.value.trim().slice(0,200)});
      return;
    }
    // Two or three boxes: a new password is being chosen, and the last one repeats it.
    const secret = filled.length > 1 ? filled[1] : filled[0], user = nameFor(filled[0])?.value.trim() || lastName, now = `${user}\n${secret.value}`;
    if (now === said) return;
    said = now;
    calmSaid = false;
    watchForms();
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
  let field = null, lastField = null, fieldTimer = 0;
  const editedFields = new WeakSet();
  const rememberedFields = new WeakMap();
  const formKey = n => {
    if (!(n instanceof HTMLInputElement) || !isName(n) || n.autocomplete === "off") return "";
    const tokens = n.autocomplete.toLowerCase().split(/\s+/);
    const known = ["name","given-name","family-name","additional-name","nickname","username","email","tel","organization","street-address","address-line1","address-line2","address-line3","address-level1","address-level2","postal-code","country","country-name"];
    const semantic = tokens.find(k => known.includes(k));
    if (semantic) return semantic;
    if (tokens.some(k => /password|one-time-code|cc-/.test(k))) return "";
    const name = `${n.name || n.id}`.toLowerCase();
    if (/pass|secret|token|otp|code|card|credit|cvv|cvc|ssn|search|query|captcha|pin|auth/.test(name)) return "";
    if (n.type === "email") return "email";
    if (n.type === "tel") return "tel";
    return /^[a-z0-9_-]{1,80}$/.test(name) ? `field:${name}` : "";
  };
  const rememberForm = root => {
    const fields = [];
    for (const n of (root ?? document).querySelectorAll("input")) {
      if (!editedFields.has(n) || !shows(n)) continue;
      const key=formKey(n),value=n.value.trim().slice(0,500);
      if (!key || value.length<2 || rememberedFields.get(n)===value) continue;
      rememberedFields.set(n,value);fields.push({key,value});if(fields.length===30)break;
    }
    if (fields.length) tell("form_values",{site:location.origin,fields});
  };
  addEventListener("submit", e => { if (e.isTrusted) rememberForm(e.target); },true);
  addEventListener("click", e => {
    if (!e.isTrusted) return;
    const button = e.composedPath().find(n => n instanceof Element && n.matches('button:not([type=button]):not([type=reset]), input[type=submit], [role=button]'));
    if (button) rememberForm(button.form ?? document);
  },true);
  const offer = n => {
    if (!(n instanceof HTMLInputElement) || !shows(n)) return;
    const secret = secrets(n.form ?? document)[0];
    const password = n.type === "password" || /password/.test(n.autocomplete);
    const credential = password || secret && nameFor(secret) === n || /username/.test(n.autocomplete);
    const key = formKey(n);
    if (!credential && !key) return;
    field = n;
    lastField = n;
    const r = n.getBoundingClientRect(), d = devicePixelRatio;
    const fresh = password && (n.autocomplete.includes("new-password") || !n.autocomplete.includes("current-password") && secrets(n.form ?? document).length > 1);
    if (credential) tell("field", { fresh, key, query:password?"":n.value.slice(0,500), site: location.origin, x: r.left * d, y: r.top * d, w: r.width * d, h: r.height * d });
    else tell("form_field",{key,query:n.value.slice(0,500),site:location.origin,x:r.left*d,y:r.top*d,w:r.width*d,h:r.height*d});
  };
  const leave = () => { clearTimeout(fieldTimer); if (field) { field = null; tell("left"); } };
  addEventListener("focusin", e => { if (e.isTrusted && navigator.userActivation.hasBeenActive) offer(e.composedPath()[0]); }, true);
  addEventListener("click", e => { if (e.isTrusted && !field && e.composedPath()[0] === document.activeElement) offer(document.activeElement); }, true);
  addEventListener("focusout", leave, true);
  addEventListener("input", e => { if (e.isTrusted) { const n=e.composedPath()[0];editedFields.add(n);leave();if(formKey(n)) fieldTimer=setTimeout(()=>{if(n===document.activeElement)offer(n)},100); } }, true);
  addEventListener("scroll", leave, true);
  addEventListener("keydown", e => { if (e.isTrusted && field && e.key === "ArrowDown") { e.preventDefault(); tell("into"); } if (e.isTrusted && field && e.key === "Escape") leave(); }, true);
  const put = (n, value) => {
    if (!n || n.disabled || n.readOnly) return;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(n, value);
    n.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true }));
    n.dispatchEvent(new Event("change", { bubbles: true }));
  };
  globalThis.dustFormFill = (site,key,value) => {
    if (location.origin !== site || !lastField?.isConnected || formKey(lastField) !== key || !shows(lastField)) return;
    put(lastField,value);
  };
  globalThis.dustFill = (site, user, value) => {
    if (location.origin !== site) return;
    const at = document.activeElement, form = at?.form ?? document, secret = at?.type === "password" ? at : secrets(form)[0];
    if (user) put(nameFor(secret) ?? (isName(at) ? at : null), user);
    if (secret) put(secret, value);
    lastName = user;
    said = `${user}\n${value}`;
    watchForms();
  };
  // A password that was just made up goes into the box and into the one that repeats it.
  globalThis.dustNew = (site, value) => {
    const at = document.activeElement;
    if (location.origin !== site || at?.type !== "password") return;
    for (const n of secrets(at.form ?? document)) if (n === at || n.autocomplete !== "current-password" && at.compareDocumentPosition(n) & Node.DOCUMENT_POSITION_FOLLOWING) put(n, value);
  };
  addEventListener("load", () => setTimeout(calm, 300), { once: true });
  // SPA forms disappear without a navigation or load event.
  // Only from the moment someone signs in until that is over: most pages never have a form like that, and need not be watched for one.
  let formCheck = 0;
  const forms = new MutationObserver(() => {
    if (!said || calmSaid) return forms.disconnect();
    if (!formCheck) formCheck = requestAnimationFrame(() => { formCheck = 0; calm(); });
  });
  watchForms = () => forms.observe(document.documentElement, {subtree: true, childList: true, attributes: true, attributeFilter: ["type", "hidden", "style", "class"]});
})();
