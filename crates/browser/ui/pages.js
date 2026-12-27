"use strict";
// What Dust says when a page can't be shown, and what websites say or ask themselves.

const REASONS = {
  name: h => [tr("There is no website at {0}", h), tr("The address may have a typing mistake, or the site is gone."), [tr("Look at the address once more"), tr("Search for the name instead"), tr("If other sites don't open either, restart your router")]],
  offline: () => [tr("You're not connected"), tr("Dust opens this page by itself as soon as the internet is back."), [tr("Is Wi-Fi on, and airplane mode off?"), tr("Is the cable plugged in, and the router on?")]],
  slow: h => [tr("{0} takes too long to answer", h), tr("The site may be busy, or your connection is slow right now."), [tr("Try again in a moment"), tr("See whether other sites open")]],
  refused: h => [tr("{0} doesn't let anyone in right now", h), tr("The computer behind this address doesn't answer."), [tr("The site may be down for a while. Try again later"), tr("A firewall, VPN or proxy can also be in the way")]],
  broken: h => [tr("The connection to {0} was cut", h), tr("It broke off before the page arrived."), [tr("Try again"), tr("If a VPN is on, try without it")]],
  circle: h => [tr("{0} sends you round in circles", h), tr("The site passes you on again and again without ever arriving."), [tr("Old cookies of the site often cause this. Delete them from the menu behind the lock"), tr("Try again")]],
  certificate: h => [tr("{0} can't prove that it is {0}", h), tr("Its certificate is wrong or has expired. Someone could be standing between you and the site, so don't type passwords or card numbers there."), [tr("Is the date of your computer right?"), tr("On a public network, sign in to that network first")]],
  answer: h => [tr("{0} sent nothing to show", h), tr("The site has a problem of its own. Nothing is wrong with your computer."), [tr("Try again in a moment")]],
  stopped: h => [tr("{0} didn't open", h), tr("Opening it was stopped before the page arrived."), []],
  other: h => [tr("{0} didn't open", h), tr("Something went wrong on the way."), [tr("Try again in a moment")]],
};

views.source = () => {
  const tools=el("header",{id:"dust-source-tools"},el("b",{textContent:tr("Page source")}),el("span",{id:"source-origin",dir:"ltr"}));
  const find=el("input",{id:"source-find",className:"box",type:"search",ariaLabel:tr("Find in source"),placeholder:tr("Find in source")});
  const code=el("textarea",{id:"source-code",readOnly:true,spellcheck:false,wrap:"off",ariaLabel:tr("Page source")});
  const wrap=button(tr("Wrap lines"),()=>{const on=code.wrap==="off";code.wrap=on?"soft":"off";wrap.ariaPressed=String(on)});wrap.ariaPressed="false";
  const count=el("small",{id:"source-count",role:"status"});
  const search=back=>{const needle=find.value.toLowerCase();if(!needle)return;const text=code.value.toLowerCase(),from=back?code.selectionStart-1:code.selectionEnd;
    let at=back?text.lastIndexOf(needle,from):text.indexOf(needle,from);if(at<0)at=back?text.lastIndexOf(needle):text.indexOf(needle);
    count.textContent=at<0?tr("Nothing matches"):"";if(at>=0){code.setSelectionRange(at,at+needle.length);code.scrollTop=(code.value.slice(0,at).match(/\n/g)?.length??0)*20;}
  };
  find.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();search(e.shiftKey)}};
  find.oninput=()=>{code.setSelectionRange(0,0);search(false)};
  tools.append(find,wrap,count);
  send("source");return el("section",{className:"source-page"},tools,code);
};
function showSource({url,text}) {
  const code=$("source-code");if(!code)return;code.value=text;$("source-origin").textContent=url;
}

/** Dunes, and a track that ends before it arrives. */
function drawing(why) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 240 120");
  svg.classList.add("lost", why);
  svg.ariaHidden = "true";
  const add = (name, given) => { const node = document.createElementNS(svg.namespaceURI, name); for (const k in given) node.setAttribute(k, given[k]); svg.append(node); };
  add("circle", { cx: 178, cy: 34, r: 13, class: "sun" });
  add("path", { d: "M0 92 Q44 52 96 76 T200 66 Q224 62 240 72 V120 H0Z", class: "far" });
  add("path", { d: "M0 104 Q60 76 122 98 T240 92 V120 H0Z", class: "near" });
  add("path", { d: "M18 116 Q62 88 104 99 T158 88", class: "track" });
  for (const [cx, cy, r] of [[170, 80, 2.2], [181, 73, 1.7], [190, 64, 1.4], [201, 58, 1.1], [209, 49, .9]]) add("circle", { cx, cy, r, class: "grain" });
  return svg;
}

views.failed = () => {
  const { why, http, name } = state.failed ?? { why: "" };
  // The next attempt has begun, and nothing is known yet.
  if (!why) return el("section", { className: "sheet start waiting", ariaBusy: "true", ariaLabel: tr("Opening {0}…", state.host || state.address) }, ...Array.from({length: 3}, () => el("div", {className: "skeleton", ariaHidden: "true"})));
  const host = state.host || state.address, [title, text, hints] = (REASONS[why] ?? REASONS.other)(host);
  const actions = el("div", { className: "actions" });
  if (why === "certificate") actions.append(button(tr("Go back"), () => send(state.can_back ? "back" : "home"), "primary"), button(tr("Try again"), () => send("reload")),
    button(tr("Details and other ways"), () => { if (performance.now() - viewSince > SETTLE_MS) send("failed_details"); }));
  else {
    actions.append(button(tr("Try again"), () => send("reload"), "primary"));
    if (why === "name") actions.append(button(tr("Search for “{0}”", host.replace(/^www\./, "")), () => send("go", { text: host.replace(/^www\./, "").replace(/\.[a-z]+$/, "").replace(/[-.]/g, " ") })));
    if (state.can_back) actions.append(button(tr("Go back"), () => send("back")));
  }
  return el("section", { className: "sheet start failed", role: "alert" }, drawing(why), el("h1", { dir: "auto", textContent: title }), el("p", { textContent: text }),
    hints.length ? el("ul", {}, ...hints.map(h => el("li", { textContent: h }))) : "", actions, http ? el("small", { textContent: tr("The site answered with the number {0}.", http) }) : name ? el("small", { dir: "ltr", textContent: name }) : "");
};
addEventListener("online", () => { if (state?.failed && ["offline", "name", "slow", "refused"].includes(state.failed.why)) send("reload"); });

// What a page says or asks. It stands still meanwhile.
let shownDialog = null;
function showDialog() {
  const p = state.prompt && state.prompt.value !== undefined ? state.prompt : null, node = $("dialog");
  node.hidden = !p;
  if (!p) { shownDialog = null; node.replaceChildren(); return; }
  if (shownDialog === p.id) return;
  shownDialog = p.id;
  if (p.kind === "password") {
    node.dataset.kind = "password-review";
    node.replaceChildren(el("span", {textContent:p.text}), button(tr("Save password"), () => send("password_review"), "primary"));
    return;
  }
  const boxes = [];
  const box = (label, given) => { const input = el("input", { className: "box", ariaLabel: label, autocomplete: "off", spellcheck: false, ...given }); boxes.push(input); return input; };
  const reply = (allow, always = false) => { if (performance.now() - promptSince > SETTLE_MS) send("answer", { id: p.id, allow, always, text: boxes[0]?.value ?? "", secret: boxes[1]?.value ?? "" }); };
  const parts = [];
  if (p.from) parts.push(el("b", { textContent: p.from }));
  parts.push(el("p", { dir: "auto", textContent: p.text }));
  if (p.kind === "sign_in") parts.push(el("div", { className: "boxes" }, box(tr("Name"), { placeholder: tr("Name") }), box(tr("Password"), { type: "password", placeholder: tr("Password") })));
  else if (p.kind === "password") {
    // The password itself stays where it is; only its place is shown.
    parts.unshift(el("span", { className: "seal icon", ariaHidden: "true", textContent: "\uE8D7" }), el("b", { dir: "auto", textContent: p.site }));
    const name = box(tr("Name"), { value: p.value, placeholder: tr("No name"), readOnly: !p.new, dir: "auto" });
    parts.push(el("div", { className: "boxes" }, name, el("span", { className: "box dots-only", ariaHidden: "true", textContent: "\u2022".repeat(10) })), el("small", { textContent: tr("Sealed with your Windows account. It never leaves this computer.") }));
  } else if (p.value != null) parts.push(box(p.text, { value: p.value }));
  const actions = el("div", { className: "actions" });
  if (p.always) actions.append(button(p.always, () => reply(false, true)));
  if (p.deny) actions.append(button(p.deny, () => reply(false)));
  actions.append(el("button", { type: "submit", className: "primary", textContent: p.allow }));
  node.dataset.kind = p.kind ?? "";
  node.replaceChildren(...parts, actions);
  node.onsubmit = e => { e.preventDefault(); reply(true); };
  node.onkeydown = e => { if (e.key === "Escape") { e.preventDefault(); reply(false); } };
  setTimeout(() => { const first = boxes[0] ?? node.querySelector(".primary"); first?.focus(); first?.select?.(); });
}
