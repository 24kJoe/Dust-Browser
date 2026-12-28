// Runs inside a website when the person presses F11. Lets the video they are watching fill the screen, or ends that.
// Answers whether it did. When not, the whole window goes full screen instead.
(async () => {
  const on = () => !!document.fullscreenElement;
  const settled = async ms => { for (const end = performance.now() + ms; !on() && performance.now() < end;) await new Promise(r => setTimeout(r, 20)); return on(); };
  if (on()) { await document.exitFullscreen().catch(() => {}); return true; }
  if (!document.fullscreenEnabled) return false;

  // How much of it can be seen.
  const seen = e => {
    const r = e.getBoundingClientRect(), wide = Math.min(r.right, innerWidth) - Math.max(r.left, 0), high = Math.min(r.bottom, innerHeight) - Math.max(r.top, 0);
    return wide > 0 && high > 0 && e.checkVisibility({ visibilityProperty: true }) ? wide * high : 0;
  };
  const films = [], look = root => { films.push(...root.querySelectorAll("video")); for (const e of root.querySelectorAll("*")) if (e.shadowRoot) look(e.shadowRoot); };
  look(document);

  // The site's own button keeps its own controls on the film. It is in a box around the film that is hardly larger.
  const button = film => {
    const size = film.getBoundingClientRect();
    for (let box = film.parentNode; box && box !== document.body; box = box.parentNode ?? box.host) {
      if (box instanceof Element) { const r = box.getBoundingClientRect(); if (r.width > size.width * 1.5 + 50 || r.height > size.height * 1.5 + 120) return null; }
      const own = [...box.querySelectorAll?.("button, [role=button]") ?? []].find(b => !b.disabled && b.getClientRects().length
        && /full[\s_-]?screen/i.test([b.getAttribute("class"), b.id, b.title, b.ariaLabel, ...Object.values(b.dataset)].join(" ")));
      if (own) return own;
    }
    return null;
  };
  // Begun, large enough to watch, and not a silent picture that only decorates the page.
  const watched = f => (!f.paused || f.currentTime > 0) && f.clientWidth >= 200 && f.clientHeight >= 110 && seen(f) > 0 && (!f.muted || f.controls || !!button(f));
  const film = films.filter(watched).sort((a, b) => (a.paused - b.paused) || seen(b) - seen(a))[0];
  if (film) {
    const own = button(film);
    if (own) { own.click(); if (await settled(400)) return true; }
    await film.requestFullscreen().catch(() => {});
    return settled(400);
  }

  // A player of another site, which cannot be looked into: the one that was clicked last.
  const frame = document.activeElement;
  if (frame?.tagName === "IFRAME" && frame.clientWidth >= 200 && frame.clientHeight >= 110 && seen(frame) > 0 && (frame.allowFullscreen || /fullscreen/.test(frame.allow))) {
    await frame.requestFullscreen().catch(() => {});
    return settled(400);
  }
  return false;
})()
