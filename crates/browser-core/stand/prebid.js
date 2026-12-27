(() => {
  const pbjs = window.pbjs = window.pbjs || {}, waiting = [...pbjs.que ?? [], ...pbjs.cmd ?? []], nothing = () => {};
  Object.assign(pbjs, { libLoaded: true, addAdUnits: nothing, addBidResponse: nothing, bidderSettings: {}, setConfig: nothing, getConfig: () => ({}), enableAnalytics: nothing, getAdserverTargeting: () => ({}), getBidResponses: () => ({}), setTargetingForGPTAsync: nothing, removeAdUnit: nothing, onEvent: nothing, aliasBidder: nothing, requestBids: o => { try { o?.bidsBackHandler?.({}, false); } catch {} return Promise.resolve({}); } });
  pbjs.que = pbjs.cmd = { push: f => { try { f(); } catch {} } };
  for (const f of waiting) pbjs.que.push(f);
})();
