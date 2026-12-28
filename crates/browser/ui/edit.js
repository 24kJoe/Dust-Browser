(part => {
  // Runs in the page, before Dust cuts, copies or pastes there. True also when it can't tell.
  let at = document, a = at.activeElement;
  for (;;) {
    if (a?.shadowRoot) { if (!a.shadowRoot.activeElement) return true; a = a.shadowRoot.activeElement; continue; }
    if (!/^I?FRAME$/.test(a?.tagName)) break;
    try { at = a.contentDocument; a = at.activeElement; } catch { return true; }
  }
  const box = a?.tagName === "TEXTAREA" || a?.tagName === "INPUT" && !/^(button|submit|reset|checkbox|radio|file|image|range|color|hidden)$/.test(a.type);
  const typed = box ? !a.readOnly && !a.disabled : !!a?.isContentEditable || at.designMode === "on";
  if (part === "paste") return typed;
  if (part === "cut" && !typed) return false;
  if (box) return a.selectionStart === null || a.selectionStart !== a.selectionEnd;
  return at.getSelection()?.type === "Range";
})
