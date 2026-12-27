(() => {
  const later = f => setTimeout(() => { try { f([]); } catch {} }, 1), had = window.apstag?._Q ?? [];
  const tam = window.apstag = { init: (_, f) => { if (typeof f === "function") later(f); }, fetchBids: (_, f) => { if (typeof f === "function") later(f); }, setDisplayBids() {}, targetingKeys: () => [], renderImp() {}, _Q: { push() {} } };
  for (const [kind, args] of had) kind === "f" ? tam.fetchBids(...args) : tam.init(...args);
})();
