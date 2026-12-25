// Runs in YouTube's own pages and its players on other sites, before anything of theirs. It takes the advertisements out of what the player is told,
// and hurries through one that comes all the same. RULES has only names of places, see film.rs.
(RULES => {
  if (!RULES.hosts.some(h => location.hostname === h || location.hostname.endsWith("." + h))) return;
  const cut = RULES.cut.map(p => p.split(".")), own = RULES.own.map(p => p.split("."));
  const { isArray } = Array, { hasOwn, keys, defineProperty, getOwnPropertyDescriptor } = Object, { apply } = Reflect;
  const has = (o, path, i) => {
    for (; i < path.length; i++) { if (!o || typeof o !== "object" || !hasOwn(o, path[i])) return false; o = o[path[i]]; }
    return true;
  };
  const prune = (o, path, i = 0) => {
    if (!o || typeof o !== "object") return;
    const name = path[i], last = i === path.length - 1;
    if (name === "[-]") { if (isArray(o)) for (let n = o.length - 1; n >= 0; n--) if (has(o[n], path, i + 1)) o.splice(n, 1); return; }
    if (name === "[]") { if (isArray(o)) for (const x of o) prune(x, path, i + 1); return; }
    if (name === "{}" || name === "*") { for (const k of keys(o)) prune(o[k], path, i + 1); return; }
    if (!hasOwn(o, name)) return;
    if (last) delete o[name]; else prune(o[name], path, i + 1);
  };
  const clean = o => { try { if (o && typeof o === "object") for (const path of cut) prune(o, path); } catch {} return o; };

  // A proxy of the engine's own function still looks like one.
  const wrap = (on, name, after) => { const now = on[name]; if (typeof now === "function") on[name] = new Proxy(now, { apply: (f, self, args) => after(apply(f, self, args)) }); };
  wrap(JSON, "parse", clean);
  wrap(Response.prototype, "json", promise => promise.then(clean));
  const answer = getOwnPropertyDescriptor(XMLHttpRequest.prototype, "response");
  if (answer?.get) defineProperty(XMLHttpRequest.prototype, "response", { ...answer, get: new Proxy(answer.get, { apply: (f, self, args) => { const got = apply(f, self, args); return self.responseType === "json" ? clean(got) : got; } }) });

  // What the page already has in it when it arrives.
  for (const root of new Set(own.map(p => p[0]))) {
    const paths = own.filter(p => p[0] === root).map(p => p.slice(1));
    const tidy = v => { try { for (const path of paths) prune(v, path); } catch {} return v; };
    let value = tidy(window[root]);
    try { defineProperty(window, root, { configurable: true, enumerable: true, get: () => value, set: v => { value = tidy(v); } }); } catch {}
  }

  let hushed = null;
  const hurry = e => {
    const film = e.target;
    if (!(film instanceof HTMLVideoElement)) return;
    const player = film.closest(".ad-showing, .ad-interrupting");
    if (!player) { if (hushed === film) { film.muted = false; hushed = null; } return; }
    if (!film.muted) { film.muted = true; hushed = film; }
    if (Number.isFinite(film.duration) && film.duration > 0 && film.currentTime < film.duration - .15) film.currentTime = film.duration - .1;
    player.querySelector(".ytp-skip-ad-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button")?.click();
  };
  for (const name of ["playing", "timeupdate", "durationchange"]) document.addEventListener(name, hurry, true);
})(/*RULES*/);
