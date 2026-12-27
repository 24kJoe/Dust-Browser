(() => {
  const fill = () => { for (const n of document.querySelectorAll(".adsbygoogle:not([data-adsbygoogle-status])")) { n.dataset.adsbygoogleStatus = "done"; n.dataset.adStatus = "unfilled"; } };
  const had = Array.isArray(window.adsbygoogle) ? window.adsbygoogle : [];
  window.adsbygoogle = { loaded: true, length: had.length, push(o) { this.length++; fill(); if (typeof o === "function") o(); } };
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", fill, { once: true }); else fill();
})();
