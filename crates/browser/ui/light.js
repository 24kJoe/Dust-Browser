// Runs in YouTube's pages. YouTube picks a format by asking what the browser can play. VP9 and AV1 are hard work for a computer whose graphics
// card doesn't know them, and H.264 is known to nearly all of them. So what this card leaves to the processor is left out of the answer.
((hosts, unheard) => {
  if (!hosts.some(h => location.hostname === h || location.hostname.endsWith("." + h))) return;
  const names = { vp9: /vp0?9/i, av1: /av01|av1/i }, heavy = type => unheard.some(f => names[f]?.test(String(type))), { apply } = Reflect;
  const wrap = (on, name, instead) => { const now = on?.[name]; if (typeof now === "function") on[name] = new Proxy(now, { apply: (f, self, args) => instead(args[0]) ?? apply(f, self, args) }); };
  for (const source of [window.MediaSource, window.ManagedMediaSource]) wrap(source, "isTypeSupported", type => heavy(type) ? false : undefined);
  wrap(HTMLMediaElement.prototype, "canPlayType", type => heavy(type) ? "" : undefined);
  wrap(window.MediaCapabilities?.prototype, "decodingInfo", about => heavy(about?.video?.contentType) ? Promise.resolve({ supported: false, smooth: false, powerEfficient: false }) : undefined);
})(/*HOSTS*/, /*UNHEARD*/);
