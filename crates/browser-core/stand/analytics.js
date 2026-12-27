(() => {
  const nothing = () => {}, name = window.GoogleAnalyticsObject || "ga", queue = window[name]?.q ?? [];
  const tracker = new Proxy({}, { get: (_, k) => k === "get" ? nothing : typeof k === "string" && k !== "then" ? nothing : undefined });
  const back = args => { const last = args[args.length - 1]; const f = typeof last === "function" ? last : last?.hitCallback; if (typeof f === "function") setTimeout(() => { try { f(tracker); } catch {} }, 1); };
  const ga = (...args) => back(args);
  Object.assign(ga, { create: () => tracker, getByName: () => tracker, getAll: () => [tracker], remove: nothing, loaded: true });
  window[name] = ga;
  for (const args of queue) back([...args]);
  const layer = window.dataLayer;
  if (Array.isArray(layer)) { const said = o => { if (typeof o?.eventCallback === "function") setTimeout(() => { try { o.eventCallback(); } catch {} }, 1); }; layer.forEach(said); const push = layer.push; layer.push = (...a) => { a.forEach(said); return push.apply(layer, a); }; }
})();
