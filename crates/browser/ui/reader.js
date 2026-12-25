(() => {
  // Text that is around an article rather than in it.
  const around = "nav, aside, footer, form, button, menu, dialog, table, sup.reference, [hidden], [aria-hidden=true], [role=navigation], [role=complementary], [role=note], [role=banner]";
  const clean = node => (node.innerText ?? "").replace(/[ \t\u00a0]+/g, " ").trim();
  // Each long paragraph speaks for the elements it is in, the closest ones most.
  const votes = new Map();
  for (const p of document.querySelectorAll("p")) {
    const letters = clean(p).length;
    if (letters < 60 || p.closest(around)) continue;
    for (let node = p.parentElement, share = letters; node && share > letters / 10; node = node.parentElement, share /= 2) votes.set(node, (votes.get(node) ?? 0) + share);
  }
  const best = [...votes].sort((a, b) => b[1] - a[1])[0]?.[0];
  if (!best) return null;
  const root = best.closest("article") ?? best;
  const parts = "h1, h2, h3, h4, p, li, blockquote, pre";
  const title = clean(document.querySelector("h1") ?? document.createElement("i")) || document.title;
  const blocks = [];
  for (const node of root.querySelectorAll(parts)) {
    const outer = node.parentElement.closest("p, li, blockquote, pre");
    if ((outer && root.contains(outer)) || node.closest(around) || !node.getClientRects().length) continue;
    const text = node.localName === "pre" ? node.innerText : clean(node);
    const kind = { P: "text", LI: "item", BLOCKQUOTE: "quote", PRE: "code" }[node.tagName] ?? "heading";
    if (text && !(kind === "heading" && text === title)) blocks.push({ kind, text });
  }
  return { title, byline: document.querySelector("meta[name=author]")?.content ?? "", rtl: getComputedStyle(root).direction === "rtl", blocks };
})()
