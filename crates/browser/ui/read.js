// What a page has to say, wherever it keeps it: in its text, in parts with an own tree, in an online document that is
// only painted, or in the words of a video. Runs once, when the person asks about the page.
(async () => {
  const MOST = 500000, within = (work, ms) => Promise.race([Promise.resolve(work).catch(() => null), new Promise(done => setTimeout(done, ms, null))]);
  const tidy = text => String(text ?? "").replace(/[ \t\u00a0]+/g, " ").replace(/\n\s*\n\s*/g, "\n\n").trim();
  const get = async (address, ms = 8000) => { const answer = await within(fetch(address, { credentials: "include" }), ms); return answer?.ok ? answer : null; };
  if (document.contentType === "application/pdf") {
    const file = await within((await get(location.href, 20000))?.blob(), 20000);
    if (!file || file.size > 40e6) return { text: "" };
    return { pdf: await new Promise(done => { const r = new FileReader(); r.onload = () => done(r.result.slice(r.result.indexOf(",") + 1)); r.onerror = () => done(""); r.readAsDataURL(file); }) };
  }

  const parts = [];
  // Google's documents and tables are painted, so their words are read from the plain form of the same address.
  const doc = /^\/document\/(?:u\/\d+\/)?d\/([\w-]+)/.exec(location.pathname), sheet = /^\/spreadsheets\/(?:u\/\d+\/)?d\/([\w-]+)/.exec(location.pathname);
  if (location.hostname === "docs.google.com" && doc) {
    const html = await within((await get(`/document/d/${doc[1]}/mobilebasic`))?.text(), 8000);
    if (html) {
      const plain = new DOMParser().parseFromString(html, "text/html");
      plain.querySelectorAll("script, style, noscript").forEach(e => e.remove());
      plain.querySelectorAll("p, li, h1, h2, h3, h4, h5, h6, tr, br").forEach(e => e.append("\n"));
      parts.push(plain.body.textContent);
    }
  } else if (location.hostname === "docs.google.com" && sheet) {
    const page = /[#&?]gid=(\d+)/.exec(location.href)?.[1] ?? "0", table = await get(`/spreadsheets/d/${sheet[1]}/gviz/tq?tqx=out:csv&gid=${page}`);
    if (/csv/.test(table?.headers.get("content-type") ?? "")) parts.push(await within(table.text(), 8000));
  }

  // What is said in a video.
  const said = [];
  if (/(^|\.)youtube\.com$/.test(location.hostname)) try {
    const tracks = document.querySelector("#movie_player")?.getPlayerResponse?.()?.captions?.playerCaptionsTracklistRenderer?.captionTracks ?? [], track = tracks.find(t => t.kind !== "asr") ?? tracks[0];
    const words = track && await within((await get(`${track.baseUrl}&fmt=json3`))?.text(), 8000);
    if (words) said.push(JSON.parse(words).events.flatMap(e => e.segs ?? []).map(s => s.utf8).join(""));
  } catch { /* The page itself is still there to be read. */ }
  for (const video of document.querySelectorAll("video")) {
    const track = [...video.textTracks].find(t => t.cues?.length);
    if (track) said.push([...track.cues].map(c => c.text ?? "").join("\n"));
  }
  if (said.length) parts.push(`What is said in the video:\n${said.join("\n")}`);

  parts.push(document.body?.innerText);
  // Parts that a page builds as elements of its own have a tree of their own.
  let looked = 0;
  const inside = root => { for (const e of root.querySelectorAll("*")) {
    if (++looked > 60000) return;
    if (!e.shadowRoot) continue;
    for (const child of e.shadowRoot.children) if (!/^(STYLE|SCRIPT|TEMPLATE|LINK)$/.test(child.tagName) && child.innerText?.trim()) parts.push(child.innerText);
    inside(e.shadowRoot);
  } };
  inside(document);
  let text = tidy(parts.filter(Boolean).join("\n\n"));
  // A page of pictures says at least what they show.
  if (text.length < 300) text = tidy([text, ...[...document.querySelectorAll("img[alt], [role=img][aria-label], svg[aria-label]")].map(e => e.alt || e.ariaLabel)].filter(Boolean).join("\n"));
  if (WAIT) await new Promise(done => setTimeout(done, WAIT));
  return { text: text.slice(0, MOST) };
})()
