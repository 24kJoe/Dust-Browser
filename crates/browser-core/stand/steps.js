// Rules of the lists that a style alone cannot say: what has certain words in it, what stands around something, what to take away or to style anew.
const steps = (rules, sheet) => {
  const regex = s => { const m = /^\/(.+)\/([imsu]*)$/s.exec(s); try { return m ? new RegExp(m[1], m[2]) : new RegExp(s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")); } catch { return /(?!)/; } };
  const plain = s => s.replace(/^(["'])(.*)\1$/s, "$2");
  const css = (text, part) => { const at = text.indexOf(":"), name = text.slice(0, at).trim(), fits = regex(plain(text.slice(at + 1).trim())), exact = !text.slice(at + 1).trim().startsWith("/"), value = plain(text.slice(at + 1).trim()); return n => { const v = getComputedStyle(n, part).getPropertyValue(name); return exact ? v === value : fits.test(v); }; };
  const each = keep => all => all.filter(keep);
  const kinds = {
    "css-selector": s => (all, first) => { if (first) return [...document.querySelectorAll(s)]; const at = /^\s*[>+~]/.test(s) ? ":scope" + s : /^\s/.test(s) ? ":scope" + s : null; return at ? all.flatMap(n => [...(/^\s*[+~]/.test(s) ? n.parentElement?.querySelectorAll(":scope > *") ?? [] : n.querySelectorAll(at))].filter(m => !/^\s*[+~]/.test(s) || beside(n, m, s))) : all.filter(n => n.matches(s)); },
    "has-text": s => { const fits = regex(plain(s)); return each(n => fits.test(n.textContent)); },
    "min-text-length": s => each(n => n.textContent.length >= Number(s)),
    "matches-css": s => each(css(s)), "matches-css-before": s => each(css(s, "::before")), "matches-css-after": s => each(css(s, "::after")),
    "matches-path": s => { const fits = regex(plain(s)); return all => fits.test(location.pathname + location.search) ? all : []; },
    "matches-attr": s => { const m = /^(["']?)(.+?)\1(?:=(["']?)(.*)\3)?$/s.exec(s), name = regex(m?.[2] ?? ""), exact = m && !m[2].startsWith("/"), value = m?.[4] === undefined ? null : regex(m[4]); return each(n => [...n.attributes].some(a => (exact ? a.name === m[2] : name.test(a.name)) && (!value || value.test(a.value)))); },
    upward: s => /^\d+$/.test(s) ? all => all.map(n => { for (let i = Number(s); i > 0 && n; i--) n = n.parentElement; return n; }).filter(Boolean) : all => all.map(n => n.parentElement?.closest(s)).filter(Boolean),
    xpath: (s, path = plain(s).replace(/\\"/g, "\"")) => (all, first) => (first ? [document] : all).flatMap(n => { const r = document.evaluate(path, n, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null); return Array.from({ length: r.snapshotLength }, (_, i) => r.snapshotItem(i)).filter(n => n.nodeType === 1); }),
  };
  // "+ .a" and "~ .a" are looked for among what stands next to it.
  const beside = (n, m, s) => { const [, sign, rest] = /^\s*([+~])\s*(.+)$/s.exec(s); return (sign === "+" ? n.nextElementSibling === m : n.compareDocumentPosition(m) & 4 && n !== m) && m.matches(rest); };
  const ready = [], fast = [];
  for (const text of rules) {
    try {
      const { selector, action } = JSON.parse(text), what = action?.type;
      if (selector.length === 1 && selector[0].type === "css-selector" && what === "style") { fast.push(`${selector[0].arg}{${action.arg.split(";").map(d => d.replace(/\s*!important\s*$/, "").trim()).filter(Boolean).map(d => d + " !important").join(";")}}`); continue; }
      ready.push({ steps: selector.map(s => kinds[s.type](s.arg)), what, arg: action?.arg, bad: 0 });
    } catch { }
  }
  if (fast.length) sheet(fast.join("\n"));
  if (!ready.length) return;
  const put = (n, arg) => { for (const part of arg.split(";")) { const at = part.indexOf(":"); if (at > 0) { const name = part.slice(0, at).trim(), value = part.slice(at + 1).replace(/!important/, "").trim(); if (n.style.getPropertyValue(name) !== value) n.style.setProperty(name, value, "important"); } } };
  const go = () => {
    for (const r of ready) {
      if (r.bad > 2) continue;
      try {
        let all = [];
        r.steps.forEach((step, i) => { all = [...new Set(step(all, i === 0))]; });
        for (const n of all) {
          if (r.what === "remove") n.remove(); else if (r.what === "style") put(n, r.arg);
          else if (r.what === "remove-attr") { if (n.hasAttribute(r.arg)) n.removeAttribute(r.arg); } else if (r.what === "remove-class") { if (n.classList.contains(r.arg)) n.classList.remove(r.arg); }
          else if (n !== document.body && n !== document.documentElement) n.style.setProperty("display", "none", "important");
        }
      } catch { r.bad++; }
    }
  };
  let timer = 0, took = 0;
  const later = () => { timer ||= setTimeout(() => { timer = 0; const at = performance.now(); go(); took = performance.now() - at; }, Math.min(2000, 120 + took * 20)); };
  const start = () => { go(); new MutationObserver(later).observe(document.documentElement, { childList: true, subtree: true }); };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start, { once: true }); else start();
};
