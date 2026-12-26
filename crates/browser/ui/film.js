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

  // YouTube holds back the first piece of a film for as long as the advertisements would have taken, when those were given out with it and then left out.
  // So a film is asked for as one without any from the start. When a page arrives with some already in it, the player asks once more.
  let plain = true, again = null, wanted = null;
  wrap2(JSON, "stringify", o => { if (plain && o && typeof o === "object" && o.playbackContext?.contentPlaybackContext) { wanted = o.videoId; o.playbackContext.contentPlaybackContext.isInlinePlaybackNoAd = true; } });
  function wrap2(on, name, before) { const now = on[name]; if (typeof now === "function") on[name] = new Proxy(now, { apply: (f, self, args) => { try { before(args[0]); } catch {} return apply(f, self, args); } }); }
  const anew = first => {
    const id = first?.videoDetails?.videoId, from = Number(first?.playerConfig?.playbackStartConfig?.startSeconds) || 0;
    if (again === id || typeof id !== "string" || first.playabilityStatus?.status !== "OK" || first.videoDetails.isLive || top !== window || location.pathname !== "/watch" || new URLSearchParams(location.search).get("v") !== id) return;
    again = id;
    let tries = 0, told = false;
    const load = () => {
      const player = document.getElementById("movie_player"), here = new URLSearchParams(location.search).get("v") === id;
      if (!here || ++tries > 600) return;
      if (typeof player?.loadVideoById !== "function") return void setTimeout(load, 15);
      // A page behind others does not start playing by itself.
      if (document.hidden) return void document.addEventListener("visibilitychange", load, { once: true });
      if (player.getCurrentTime?.() > from + .5) return;
      wanted = null;
      player.loadVideoById(id, from);
      // A player that is only half there takes the call and does nothing.
      setTimeout(() => { if (wanted !== id) load(); }, 300);
      if (told) return;
      told = true;
      setTimeout(() => {
        const list = document.querySelector("yt-playlist-manager"), data = list?.getPlaylistData?.();
        if (data && /[?&]list=/.test(location.search) && !player.getPlaylistId?.()) { list.setPlaylistData?.(data); list.setPlayerPlaybackControlData?.({ playlistPanelRenderer: data }); }
        // It was fine before, so this way of asking is no longer welcome.
        const status = player.getPlayerResponse?.()?.playabilityStatus?.status;
        if (status && status !== "OK" && new URLSearchParams(location.search).get("v") === id) { plain = false; player.loadVideoById(id, from); }
      }, 2500);
    };
    load();
  };
  const advertises = o => !!(o && typeof o === "object" && (o.adPlacements || o.adSlots || o.playerAds));

  // What the page already has in it when it arrives.
  for (const root of new Set(own.map(p => p[0]))) {
    const paths = own.filter(p => p[0] === root).map(p => p.slice(1));
    const tidy = v => { try { for (const path of paths) prune(v, path); } catch {} return v; };
    const first = v => { const had = root === "ytInitialPlayerResponse" && advertises(v); tidy(v); if (had) try { anew(v); } catch {} return v; };
    let value = first(window[root]);
    try { defineProperty(window, root, { configurable: true, enumerable: true, get: () => value, set: v => { value = first(v); } }); } catch {}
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
