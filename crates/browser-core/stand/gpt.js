(() => {
  const nothing = () => {}, none = () => null, list = () => [];
  const own = more => { const o = new Proxy(more, { get: (t, k) => k in t ? t[k] : typeof k === "string" && k !== "then" ? /^(get|is)/.test(k) ? none : () => o : undefined }); return o; };
  const slots = [], slot = (path, size, id) => { const s = own({ getAdUnitPath: () => path, getSlotElementId: () => id ?? "", getTargeting: list, getTargetingKeys: list, getSizes: list }); slots.push(s); return s; };
  const ears = {}, service = own({ getSlots: () => slots, getTargeting: list, getTargetingKeys: list, isInitialLoadDisabled: () => false, addEventListener: (n, f) => { (ears[n] ??= []).push(f); return service; }, refresh: nothing });
  const g = window.googletag = window.googletag || {}, waiting = Array.isArray(g.cmd) ? g.cmd : [];
  Object.assign(g, {
    apiReady: true, pubadsReady: true, pubads: () => service, companionAds: () => service, content: () => service, enableServices: nothing, disablePublisherConsole: nothing, destroySlots: () => true, setConfig: nothing, getVersion: () => "1",
    defineSlot: slot, defineOutOfPageSlot: (path, id) => slot(path, [], id), sizeMapping: () => { const m = { addSize: () => m, build: list }; return m; }, openConsole: nothing, enums: { OutOfPageFormat: {} },
    display: id => { for (const f of ears.slotRenderEnded ?? []) try { f({ isEmpty: true, slot: slots.find(s => s.getSlotElementId() === id) ?? slots[0], size: null }); } catch {} },
    cmd: { push: (...all) => { for (const f of all) try { f.call(g); } catch {} return 1; } },
  });
  for (const f of waiting) g.cmd.push(f);
})();
