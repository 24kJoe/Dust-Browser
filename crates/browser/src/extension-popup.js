(() => {
  if (window !== window.top || !document.body) return;
  let previous = "";
  const measure = () => {
    const body = document.body;
    const style = getComputedStyle(body);
    const rect = body.getBoundingClientRect();
    const width = Math.ceil(Math.max(body.scrollWidth, rect.width) + parseFloat(style.marginLeft || 0) + parseFloat(style.marginRight || 0));
    const height = Math.ceil(Math.max(document.compatMode === "BackCompat" ? 0 : body.scrollHeight, rect.height, ...Array.from(body.children, child => child.getBoundingClientRect().bottom - rect.top)) + parseFloat(style.marginTop || 0) + parseFloat(style.marginBottom || 0));
    const size = [Math.min(800, Math.max(160, width)), Math.min(600, Math.max(80, height))];
    const next = JSON.stringify(size);
    if (next !== previous) { previous = next; window.chrome.webview.postMessage(size); }
  };
  new ResizeObserver(measure).observe(document.body);
  new MutationObserver(measure).observe(document.body, {childList:true, subtree:true, attributes:true});
  addEventListener("keydown", event => {
    if (event.key === "Escape") window.chrome.webview.postMessage("close");
  });
  measure();
})();
