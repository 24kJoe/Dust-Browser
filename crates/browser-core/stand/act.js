// What rules of the public lists may ask for on the sites they name. They bring only names and values; everything that is done is written here.
const act = (() => {
  const { apply, construct } = Reflect, { defineProperty, getOwnPropertyDescriptor, keys, hasOwn } = Object;
  const never = /(?!)/, any = /(?:)/, wide = s => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const regex = (s = "") => { if (!s || s === "*") return any; const m = /^\/(.+)\/([a-z]*)$/.exec(s); try { return m ? new RegExp(m[1], m[2].replace("g", "")) : new RegExp(wide(s)); } catch { return never; } };
  // With a "!" in front it means everything else.
  const like = (s = "") => { const not = s[0] === "!", r = regex(not ? s.slice(1) : s); return text => r.test(text) !== not; };
  const text = v => { try { return typeof v === "function" ? Function.prototype.toString.call(v) : typeof v === "object" && v?.handleEvent ? String(v.handleEvent) : String(v); } catch { return ""; } };
  // Whoever asks what a function looks like hears of the engine's own.
  const known = new WeakMap;
  const hide = (now, f) => { known.set(now, f); return now; };
  Function.prototype.toString = hide(new Proxy(Function.prototype.toString, { apply: (f, self, args) => Reflect.apply(f, known.get(self) ?? self, args) }), Function.prototype.toString);
  const wrap = (on, name, instead) => { const now = on?.[name]; if (typeof now === "function") on[name] = hide(new Proxy(now, { apply: (f, self, args) => instead(f, self, args) }), now); };
  const nothing = () => {};
  let magic = "";
  const abort = () => {
    if (!magic) { magic = Math.random().toString(36).slice(2, 12); addEventListener("error", e => { if (e.message?.includes(magic)) { e.preventDefault(); e.stopImmediatePropagation(); } }, true); }
    throw new ReferenceError(magic);
  };
  // Waits along "a.b.c" until the last part's owner is there.
  const along = (path, found, owner = window) => {
    const at = path.indexOf("."), name = at < 0 ? path : path.slice(0, at), rest = at < 0 ? "" : path.slice(at + 1);
    if (!rest) return found(owner, name);
    let value = owner[name];
    if (value && /object|function/.test(typeof value)) return along(rest, found, value);
    const had = getOwnPropertyDescriptor(owner, name);
    if (had && !had.configurable) return;
    defineProperty(owner, name, { configurable: true, enumerable: true, get: () => value, set: v => { value = v; if (v && /object|function/.test(typeof v)) along(rest, found, v); } });
  };
  const place = (path, make) => along(path, (owner, name) => { const had = getOwnPropertyDescriptor(owner, name); if (!had || had.configurable) defineProperty(owner, name, { configurable: true, enumerable: true, ...make(owner[name], had) }); });
  const values = {
    undefined: undefined, false: false, true: true, null: null, "": "", "''": "", '""': "", yes: "yes", no: "no", noopFunc: nothing, trueFunc: () => true, falseFunc: () => false, noopCallbackFunc: () => nothing,
    noopPromiseResolve: () => Promise.resolve(new Response()), noopPromiseReject: () => Promise.reject(),
  };
  const constant = s => {
    if (s === "emptyArr" || s === "[]") return { value: [] };
    if (s === "emptyObj" || s === "{}") return { value: {} };
    if (hasOwn(values, s)) return { value: values[s] };
    return /^-?\d+(\.\d+)?$/.test(s) && Math.abs(Number(s)) <= 0x7fff ? { value: Number(s) } : null;
  };
  const prune = (o, path, i = 0) => {
    if (!o || typeof o !== "object") return;
    const name = path[i], last = i === path.length - 1;
    if (name === "[-]") { if (Array.isArray(o)) for (let n = o.length - 1; n >= 0; n--) { let at = o[n]; if (path.slice(i + 1).every(p => at && typeof at === "object" && hasOwn(at, p) && ((at = at[p]), true))) o.splice(n, 1); } return; }
    if (name === "[]" || name === "{}" || name === "*") { for (const k of keys(o)) prune(o[k], path, i + 1); return; }
    if (!hasOwn(o, name)) return;
    if (last) delete o[name]; else prune(o[name], path, i + 1);
  };
  const reaches = (o, path) => path.every(p => p === "[]" || p === "*" || p === "{}" ? (o = o && Object.values(o)[0], !!o) : !!o && typeof o === "object" && hasOwn(o, p) && ((o = o[p]), true));
  const watch = work => {
    const go = () => { try { work(); } catch {} };
    let timer = 0;
    const start = () => { go(); new MutationObserver(() => { timer ||= setTimeout(() => { timer = 0; go(); }, 60); }).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style"] }); };
    if (document.readyState === "loading") addEventListener("DOMContentLoaded", start, { once: true }); else start();
  };
  // "method:POST /ads/" and the like.
  const request = (rule = "") => {
    const parts = rule.split(/\s+/).filter(Boolean).map(p => { const m = /^(url|method|mode|body|credentials|headers|referrer|type):(.+)$/.exec(p); return m ? [m[1], like(m[2])] : ["url", like(p)]; });
    return about => parts.every(([k, fits]) => fits(String(about[k] ?? "")));
  };
  const timers = (name, rule, change) => {
    const [needle, delay] = rule, fits = like(needle), lag = delay && delay !== "*" ? delay : "";
    const right = ms => !lag || (lag[0] === "!" ? Number(lag.slice(1)) !== ms : Number(lag) === ms);
    wrap(window, name, (f, self, args) => { try { if (fits(text(args[0])) && right(Number(args[1]) || 0)) args = change([...args]); } catch {} return apply(f, self, args); });
  };
  const faster = (name, [needle, delay = "", boost]) => { const by = Math.min(50, Math.max(.001, Number(boost) || .05)); timers(name, [needle, delay || (delay === "" ? "1000" : delay)], args => { args[1] *= by; return args; }); };
  const store = (box, [name, value]) => { if (value === "$remove$") return box().removeItem(name); const v = value === "emptyArr" ? "[]" : value === "emptyObj" ? "{}" : value; if (/^(|undefined|null|true|false|yes|no|on|off|accept|reject|accepted|rejected|\[\]|\{\}|-?\d{1,5})$/i.test(v)) box().setItem(name, v); };
  const calm = () => {
    const quiet = class { constructor() { this.onDetected = () => this; this.onNotDetected = f => { try { f(); } catch {} return this; }; this.on = (yes, f) => { if (!yes) try { f(); } catch {} return this; }; this.setOption = this.options = this.clearEvent = this.emitEvent = () => this; this.check = () => true; } };
    for (const n of ["FuckAdBlock", "BlockAdBlock", "SniffAdBlock"]) place(n, () => ({ get: () => quiet, set: nothing }));
    for (const n of ["fuckAdBlock", "blockAdBlock", "sniffAdBlock"]) { const one = new quiet; place(n, () => ({ get: () => one, set: nothing })); }
  };

  const doing = {
    aopr: ([path]) => place(path, () => ({ get: abort, set: nothing })),
    aopw: ([path]) => place(path, value => ({ get: () => value, set: abort })),
    acs: ([path, needle, source]) => {
      const fits = like(needle), from = source ? regex(source) : null;
      const check = () => { const s = document.currentScript; if (s instanceof HTMLScriptElement && (from ? from.test(s.src) : !s.src || s.src.startsWith("data:")) && fits(s.textContent || (s.src.startsWith("data:") ? decodeURIComponent(s.src) : ""))) abort(); };
      place(path, (value, had) => ({ get() { check(); return had?.get ? had.get.call(this) : value; }, set(v) { check(); if (had?.set) had.set.call(this, v); else value = v; } }));
    },
    aost: ([path, needle]) => { const fits = like(needle); place(path, (value, had) => ({ get() { if (fits(String(new Error().stack).split("\n").slice(2).join("\n").replaceAll(document.location.href, "inlineScript"))) abort(); return had?.get ? had.get.call(this) : value; }, set: v => { value = v; } })); },
    set: ([path, to]) => { const c = constant(to ?? ""); if (c) place(path, now => now !== undefined && now !== null && c.value !== undefined && c.value !== null && typeof now !== typeof c.value ? {} : { get: () => c.value, set: nothing }); },
    nostif: rule => { if (rule[0] || rule[1]) timers("setTimeout", rule, args => { args[0] = nothing; return args; }); },
    nosiif: rule => { if (rule[0] || rule[1]) timers("setInterval", rule, args => { args[0] = nothing; return args; }); },
    stb: rule => faster("setTimeout", rule),
    sib: rule => faster("setInterval", rule),
    aeld: ([type, needle]) => { const kind = like(type), fits = like(needle); wrap(EventTarget.prototype, "addEventListener", (f, self, args) => { try { if (kind(String(args[0])) && fits(text(args[1]))) return; } catch {} return apply(f, self, args); }); },
    nowoif: ([rule = "", second]) => { const fits = rule === "1" ? like(second) : rule === "0" ? like("!" + (second ?? "")) : like(rule); veil?.refuse(args => fits(args.join(" "))); },
    fetch: ([rule]) => { const fits = request(rule); wrap(window, "fetch", (f, self, args) => { try { const [a, b] = args, r = a instanceof Request ? a : null; if (fits({ url: r ? r.url : String(a), method: b?.method ?? r?.method ?? "GET", mode: b?.mode ?? r?.mode, body: b?.body, credentials: b?.credentials ?? r?.credentials })) return Promise.resolve(new Response("", { status: 200, statusText: "OK" })); } catch {} return apply(f, self, args); }); },
    xhr: ([rule]) => {
      const fits = request(rule), about = new WeakMap;
      wrap(XMLHttpRequest.prototype, "open", (f, self, args) => { about.set(self, { method: String(args[0]), url: String(args[1]) }); return apply(f, self, args); });
      wrap(XMLHttpRequest.prototype, "send", (f, self, args) => {
        const what = about.get(self);
        if (!what || !fits(what)) return apply(f, self, args);
        const empty = self.responseType === "json" ? {} : self.responseType === "arraybuffer" ? new ArrayBuffer(0) : self.responseType === "blob" ? new Blob([]) : "";
        setTimeout(() => { for (const [k, v] of Object.entries({ readyState: 4, status: 200, statusText: "OK", responseURL: what.url, response: empty, ...(typeof empty === "string" ? { responseText: "" } : {}) })) defineProperty(self, k, { configurable: true, value: v }); for (const n of ["readystatechange", "load", "loadend"]) self.dispatchEvent(n === "readystatechange" ? new Event(n) : new ProgressEvent(n)); }, 1);
      });
    },
    json: ([places = "", needed = ""]) => {
      const cut = places.split(/\s+/).filter(Boolean).map(p => p.split(".")), must = needed.split(/\s+/).filter(Boolean).map(p => p.split("."));
      if (!cut.length) return;
      const clean = o => { try { if (o && typeof o === "object" && must.every(p => reaches(o, p))) for (const p of cut) prune(o, p); } catch {} return o; };
      wrap(JSON, "parse", (f, self, args) => clean(apply(f, self, args)));
      wrap(Response.prototype, "json", (f, self, args) => apply(f, self, args).then(clean));
    },
    ra: ([names, selector, when = ""]) => { const all = names.split(/\s*\|\s*/), at = selector || all.map(a => `[${CSS.escape(a)}]`).join(), go = () => { for (const n of document.querySelectorAll(at)) for (const a of all) if (n.hasAttribute(a)) n.removeAttribute(a); };
      // Before the part has a chance to use it.
      if (/asap/.test(when)) { const eye = new MutationObserver(go); eye.observe(document, { childList: true, subtree: true }); addEventListener("load", () => setTimeout(() => eye.disconnect(), 10000), { once: true }); }
      watch(go);
    },
    rc: ([names, selector]) => { const all = names.split(/\s*\|\s*/), at = selector || all.map(c => "." + CSS.escape(c)).join(); watch(() => { for (const n of document.querySelectorAll(at)) for (const c of all) if (n.classList.contains(c)) n.classList.remove(c); }); },
    rmnt: ([kind = "", needle]) => {
      const name = /^\/.*\/$/.test(kind) ? regex(kind) : new RegExp("^" + wide(kind) + "$", "i"), fits = like(needle);
      const see = n => { if (name.test(n.nodeName.toLowerCase()) && n !== document.currentScript && n.textContent && fits(n.textContent)) n.textContent = ""; };
      const all = root => { see(root); if (root.childNodes?.length) { const walk = document.createTreeWalker(root); while (walk.nextNode()) see(walk.currentNode); } };
      if (document.documentElement) all(document.documentElement);
      const eye = new MutationObserver(list => { for (const m of list) for (const n of m.addedNodes) all(n); });
      eye.observe(document, { childList: true, subtree: true });
      addEventListener("load", () => setTimeout(() => eye.disconnect(), 4000), { once: true });
    },
    noinner: ([selector, needle]) => {
      const had = getOwnPropertyDescriptor(Element.prototype, "innerHTML"), fits = like(needle), here = n => { try { return !selector || n.matches(selector); } catch { return false; } };
      defineProperty(Element.prototype, "innerHTML", { ...had, set: hide(function (v) { if (here(this) && fits(String(v))) return; had.set.call(this, v); }, had.set) });
    },
    norefresh: () => {
      const go = () => { const m = document.querySelector('meta[http-equiv="refresh" i][content]'); if (!m) return; const after = Math.max(0, Math.min(parseFloat(m.content) || 0, 60) - .3); setTimeout(() => window.stop(), after * 1000); };
      if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", go, { once: true }); else go();
    },
    // Only plain values, or what another attribute of the same part says.
    setattr: ([selector, name, value = ""]) => {
      const other = /^\[([\w-]+)\]$/.exec(value)?.[1];
      if (/^on|^srcdoc$/i.test(name) || !other && !/^(|true|false|-?\d{1,5})$/.test(value)) return;
      watch(() => { for (const n of document.querySelectorAll(selector)) { const v = other ? n.getAttribute(other) : value; if (v !== null && !/^\s*(javascript|data):/i.test(v) && n.getAttribute(name) !== v) n.setAttribute(name, v); } });
    },
    noraf: ([needle]) => { if (!needle) return; const fits = like(needle); wrap(window, "requestAnimationFrame", (f, self, args) => { try { if (fits(text(args[0]))) args = [nothing]; } catch {} return apply(f, self, args); }); },
    nonewtab: () => document.addEventListener("click", e => { const a = e.target?.closest?.("a[target]"); if (a && a.target !== "_self") { e.preventDefault(); e.stopPropagation(); } }, true),
    // The page hears that something looks as it would without Dust.
    spoofcss: ([selector, ...pairs]) => {
      const said = new Map; for (let i = 0; i + 1 < pairs.length; i += 2) said.set(pairs[i].replace(/-([a-z])/g, (_, c) => c.toUpperCase()), pairs[i + 1]);
      const here = n => { try { return n.matches(selector); } catch { return false; } };
      wrap(window, "getComputedStyle", (f, self, args) => { const s = apply(f, self, args); if (!here(args[0])) return s; return new Proxy(s, { get: (s, k) => { if (said.has(k)) return said.get(k); if (k === "getPropertyValue") return name => said.get(name.replace(/-([a-z])/g, (_, c) => c.toUpperCase())) ?? s.getPropertyValue(name); const v = s[k]; return typeof v === "function" ? v.bind(s) : v; } }); });
      wrap(Element.prototype, "getBoundingClientRect", (f, self, args) => { const r = apply(f, self, args), h = parseFloat(said.get("height")), w = parseFloat(said.get("width")); return (h >= 0 || w >= 0) && here(self) ? new DOMRect(r.x, r.y, w >= 0 ? w : r.width, h >= 0 ? h : r.height) : r; });
      for (const [name, key] of [["offsetHeight", "height"], ["offsetWidth", "width"], ["clientHeight", "height"], ["clientWidth", "width"]]) {
        const v = parseFloat(said.get(key)); if (!(v >= 0)) continue;
        const on = name.startsWith("offset") ? HTMLElement.prototype : Element.prototype, had = getOwnPropertyDescriptor(on, name);
        defineProperty(on, name, { ...had, get: hide(function () { return here(this) ? v : had.get.call(this); }, had.get) });
      }
    },
    // One of the things that a function is given becomes something plain. Never where text turns into a script, and an attribute can only become empty.
    swap: ([path, at, to = "", key, needle]) => {
      const n = Number(at), plain = /^json:"([\w .#\/-]{0,60})"$/.exec(to), c = plain ? { value: plain[1] } : constant(to), sets = /setAttribute$/.test(path);
      if (!c || !(n >= 0 && n < 8) || /eval|Function|setTimeout|setInterval|write|HTML|insert|Fragment|script|open|location|import|assign|fetch|send/i.test(path) || sets && c.value !== "") return;
      const fits = key === "condition" ? like(needle) : () => true;
      along(path, (owner, name) => wrap(owner, name, (f, self, args) => { try { if (n < args.length && fits(text(args[n]))) { args = [...args]; args[n] = c.value; } } catch {} return apply(f, self, args); }));
    },
    noeval: ([needle]) => { const fits = like(needle); wrap(window, "eval", (f, self, args) => fits(String(args[0])) ? undefined : apply(f, self, args)); },
    nobab: () => {
      const signs = [/\.bab_elementid.$/, /babasbm/, /blockadblock/i, /getItem\('babn'\)/];
      const bad = v => typeof v === "string" && signs.some(s => s.test(v));
      wrap(window, "setTimeout", (f, self, args) => bad(args[0]) ? 0 : apply(f, self, args));
      wrap(window, "eval", (f, self, args) => { if (!bad(args[0])) return apply(f, self, args); document.body?.style.removeProperty("visibility"); });
    },
    nofab: calm,
    popads: () => { for (const n of ["PopAds", "popns"]) { try { delete window[n]; } catch {} place(n, () => ({ get: () => ({}), set: nothing })); } },
    local: rule => store(() => localStorage, rule),
    session: rule => store(() => sessionStorage, rule),
    cookie: ([name, value, path = "/"]) => { if (/^(true|false|yes|no|ok|on|off|accept(ed)?|reject(ed)?|allow|deny|\d{1,5})$/i.test(value)) document.cookie = `${encodeURIComponent(name)}=${value}; path=${path === "none" ? "" : "/"}`; },
    uncookie: ([name]) => { const fits = regex(name), go = () => { for (const c of document.cookie.split(";")) { const n = c.split("=")[0].trim(); if (n && fits.test(n)) for (const d of ["", `; domain=${location.hostname}`, `; domain=.${location.hostname.replace(/^www\./, "")}`]) document.cookie = `${n}=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/${d}`; } }; go(); addEventListener("beforeunload", go); },
    nowebrtc: () => { if (window.RTCPeerConnection) window.RTCPeerConnection = new Proxy(window.RTCPeerConnection, { construct: () => ({ close: nothing, createDataChannel: () => ({}), createOffer: () => Promise.reject(), setRemoteDescription: nothing, addEventListener: nothing }) }); },
  };
  return (what, args) => { try { doing[what]?.(args.map(String)); } catch (e) { } };
})();
