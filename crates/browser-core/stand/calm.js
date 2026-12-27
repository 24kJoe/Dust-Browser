(() => {
  class Quiet { constructor() { this.onDetected = () => this; this.onNotDetected = f => { try { f(); } catch {} return this; }; this.on = (yes, f) => { if (!yes) try { f(); } catch {} return this; }; this.setOption = this.clearEvent = this.emitEvent = () => this; this.check = () => true; } }
  for (const n of ["FuckAdBlock", "BlockAdBlock", "SniffAdBlock"]) { window[n] = Quiet; window[n[0].toLowerCase() + n.slice(1)] = new Quiet; }
})();
