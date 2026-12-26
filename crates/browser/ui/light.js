// Runs in YouTube's pages when "Lighter videos" is on. YouTube picks a format by asking what the browser can play. VP9 and AV1 are hard work
// for a computer whose graphics card doesn't know them, and H.264 is known to nearly all of them. So the first two are left out of the answer.
(hosts => {
  if (!hosts.some(h => location.hostname === h || location.hostname.endsWith("." + h))) return;
  const heavy = type => /vp0?9|av01|av1/i.test(String(type)), { apply } = Reflect;
  const wrap = (on, name, instead) => { const now = on?.[name]; if (typeof now === "function") on[name] = new Proxy(now, { apply: (f, self, args) => instead(args[0]) ?? apply(f, self, args) }); };
  for (const source of [window.MediaSource, window.ManagedMediaSource]) wrap(source, "isTypeSupported", type => heavy(type) ? false : undefined);
  wrap(HTMLMediaElement.prototype, "canPlayType", type => heavy(type) ? "" : undefined);
  wrap(window.MediaCapabilities?.prototype, "decodingInfo", about => heavy(about?.video?.contentType) ? Promise.resolve({ supported: false, smooth: false, powerEfficient: false }) : undefined);
})(/*HOSTS*/);
