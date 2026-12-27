// The word at the cursor of the box that is in use, so that Dust can look it up. With `pick` it is selected too, to be written over.
(pick => {
  let box = document.activeElement;
  for (let inner; (inner = box?.shadowRoot?.activeElement ?? (box?.tagName === "IFRAME" ? box.contentDocument?.activeElement : null)); ) box = inner;
  if (!box || box.spellcheck === false || box.readOnly || box.disabled || box.type === "password") return null;
  const around = (text, at) => {
    const letter = /[\p{L}\p{M}'\u2019]/u;
    let from = at, to = at;
    while (from > 0 && at - from < 40 && letter.test(text[from - 1])) from--;
    while (to < text.length && to - at < 40 && letter.test(text[to])) to++;
    while (from < to && /['\u2019]/.test(text[from])) from++;
    while (to > from && /['\u2019]/.test(text[to - 1])) to--;
    // Part of an address, a name of a file or a number is no word.
    return to - from < 2 || /[\d@_\/\\]/.test((text[from - 1] ?? "") + (text[to] ?? "")) ? null : [from, to];
  };
  if (typeof box.value === "string") {
    if (typeof box.selectionStart !== "number" || box.selectionStart !== box.selectionEnd) return null;
    const found = around(box.value, box.selectionStart);
    if (found && pick) box.setSelectionRange(...found);
    return found && box.value.slice(...found);
  }
  const chosen = box.ownerDocument.getSelection(), node = chosen?.focusNode;
  if (!box.isContentEditable || !chosen.isCollapsed || node?.nodeType !== 3) return null;
  const found = around(node.data, chosen.focusOffset);
  if (found && pick) chosen.setBaseAndExtent(node, found[0], node, found[1]);
  return found && node.data.slice(...found);
})
