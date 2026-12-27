// Runs in a page nobody has looked at for a while. Tells where it is scrolled to, and what the site
// keeps for this tab alone, if it can be loaded again without losing anything. Or nothing.
(() => {
  const all = (root, what) => [...root.querySelectorAll(what)];
  try {
    if (document.contentType !== "text/html" || onbeforeunload || document.pictureInPictureElement) return null;
    // Something may have been typed in a frame, which cannot be read from here.
    if (document.activeElement?.matches("iframe, frame, object, embed")) return null;
    for (const box of all(document, "input, textarea, select")) {
      if (box.type === "hidden" || box.type === "submit" || box.type === "button" || box.type === "reset" || box.type === "image") continue;
      if (box.type === "checkbox" || box.type === "radio") { if (box.checked !== box.defaultChecked) return null; continue; }
      if (box.tagName === "SELECT") { if ([...box.options].some(o => o.defaultSelected) ? [...box.options].some(o => o.selected !== o.defaultSelected) : box.selectedIndex > 0) return null; continue; }
      if (box.type === "range" || box.type === "color") { if (box.defaultValue && box.value !== box.defaultValue) return null; continue; }
      // Many sites write what is typed back as if it had always been there, so any text counts.
      if (box.value && box.type !== "search" && !box.closest("[role=search]")) return null;
    }
    if (document.designMode === "on" || all(document, "[contenteditable]:not([contenteditable=false])").some(e => e.textContent.trim())) return null;
    const kept = Object.entries(sessionStorage);
    if (kept.reduce((sum, [key, value]) => sum + key.length + value.length, 0) > 1000000) return null;
    return { at: [Math.round(scrollX), Math.round(scrollY)], origin: location.origin, kept };
  } catch { return null; }
})()
