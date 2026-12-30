// Saved passwords: the list, what is wrong with some of them, and how Dust deals with them.

let vaultAt = "list", vaultWords = "", vaultEdit = null, vaultSite = null, vaultSiteWords = "", logins = [], neverAsked = [], checkup = null, leaks = null, unlocking = false;
const DOTS = "\u2022".repeat(8);
const vaultParts = { list: ["Passwords", "\uE8D7"], checkup: ["Checkup", "\uEA18"], settings: ["Settings", "\uE713"] };

views.passwords = () => {
  send("passwords");
  const nav = el("nav", { className: "marks", ariaLabel: tr("Passwords") }, el("div", { className: "part" }, ...Object.entries(vaultParts).map(([name, [label, glyph]]) => {
    const b = button("", () => openVault(name));
    b.dataset.vault = name;
    b.append(el("span", { className: "icon", ariaHidden: "true", textContent: glyph }), el("span", { textContent: tr(label) }));
    return b;
  })));
  setTimeout(drawVault);
  return wholePage("vault", tr("Passwords"), nav, el("div", { id: "vault" }));
};
function openVault(name) {
  vaultAt = name;
  vaultEdit = null;
  vaultSite = null;
  vaultSiteWords = "";
  drawVault();
  toTop();
  if (byMouse() && $("vault")) play($("vault"), [{ opacity: 0, transform: "translateY(5px)" }, { opacity: 1, transform: "none" }], 150);
}
function drawVault() {
  if (!$("vault")) return;
  if (vaultSite && !logins.some(l => siteKey(l) === vaultSite)) vaultSite = null;
  for (const b of document.querySelectorAll("[data-vault]")) if (b.dataset.vault === vaultAt) b.ariaCurrent = "page"; else b.removeAttribute("aria-current");
  $("vault").replaceChildren(el("h1", { textContent: tr(vaultParts[vaultAt][0]) }), ...{ list: vaultList, checkup: vaultCheckup, settings: vaultSettings }[vaultAt]());
}
function showLogins(data) {
  ({ logins, never: neverAsked } = data);
  const there = id => logins.some(l => l.id === id);
  if (checkup) checkup = { weak: checkup.weak.filter(there), reused: checkup.reused.map(g => g.filter(there)).filter(g => g.length > 1) };
  if (leaks) leaks = leaks.filter(there);
  drawVault();
}

const small = (glyph, label, does) => { const b = button(glyph, does, "icon"); b.title = b.ariaLabel = label; return b; };
const faceOf = l => el("span", { className: "face" }, l.icon ? el("img", { src: l.icon, alt: "" }) : [...l.host.replace(/^www\./, "")][0]?.toUpperCase() ?? "?");
function loginRow(l, why = "") {
  if (vaultEdit === l.id) return editLogin(l);
  const secret = el("span", { className: "secret", textContent: DOTS });
  const show = small("\uE890", tr("Show"), () => { if (secret.dataset.shown) { delete secret.dataset.shown; secret.textContent = DOTS; show.title = show.ariaLabel = tr("Show"); } else send("password_show", { id: l.id }); });
  show.classList.add("show");
  const open = button("", () => send("password_visit", { id: l.id }), "words");
  open.title = tr("Open {0}", l.host);
  open.append(el("b", { dir: "auto", textContent: l.host }), el("small", { dir: "auto", textContent: l.user || tr("No name") }));
  const node = el("div", { className: "login" }, faceOf(l), open, why ? el("span", { className: "why", textContent: why }) : secret, ...(why ? [] : [show]),
    small("\uE77B", tr("Copy name"), () => send("password_user", { id: l.id })), small("\uE8C8", tr("Copy password"), () => send("password_copy", { id: l.id })),
    small("\uE70F", tr("Edit"), () => { vaultEdit = l.id; drawVault(); document.querySelector(".login-edit input")?.focus(); }), small("\uE74D", tr("Delete"), () => send("password_remove", { id: l.id })));
  node.dataset.id = l.id;
  return node;
}
function showSecret({ id, text }) {
  const node = document.querySelector(`.login[data-id="${Number(id)}"]`), secret = node?.querySelector(".secret");
  if (!secret) return;
  secret.textContent = text;
  secret.dataset.shown = "1";
  const show = node.querySelector(".show");
  if (show) show.title = show.ariaLabel = tr("Hide");
  // Nobody should find it on the screen later.
  setTimeout(() => { if (secret.isConnected && secret.dataset.shown) show?.click(); }, 60000);
}

/** The boxes for a new account, or for one that is changed. */
function editLogin(l) {
  const box = (label, given) => el("input", { className: "box", ariaLabel: label, placeholder: label, autocomplete: "off", spellcheck: false, ...given });
  const site = box(tr("Address of the site"), { value: l?.host ?? "", readOnly: !!l, dir: "ltr" }), user = box(tr("Name or email"), { value: l?.user ?? "", dir: "auto", maxLength: 200 });
  const secret = box(l ? tr("New password, or empty to keep it") : tr("Password"), { type: "password", dir: "ltr", maxLength: 500 }); secret.id = "vault-secret";
  const eye = small("\uE890", tr("Show"), () => { const on = secret.type === "password"; secret.type = on ? "text" : "password"; eye.title = eye.ariaLabel = on ? tr("Hide") : tr("Show"); });
  const length = el("input", { type: "range", min: 10, max: 40, value: 18, ariaLabel: tr("Length") }), count = el("output", { textContent: "18" });
  const [digits, digitsLine] = tick(tr("Digits"), { checked: true }), [signs, signsLine] = tick(tr("Signs"), { checked: true });
  const make = () => { count.textContent = length.value; send("password_make", { length: Number(length.value), digits: digits.checked, signs: signs.checked }); };
  length.oninput = digits.onchange = signs.onchange = make;
  const form = el("form", { className: "login-edit card", noValidate: true }, el("div", { className: "boxes" }, site, user), el("div", { className: "secret-line" }, secret, eye, button(tr("Make a strong one"), make)),
    el("div", { className: "maker" }, el("label", {}, tr("Length"), length, count), digitsLine, signsLine),
    el("div", { className: "actions" }, button(tr("Cancel"), () => { vaultEdit = null; drawVault(); }), el("button", { type: "submit", className: "primary", textContent: tr("Save") })));
  form.onsubmit = e => {
    e.preventDefault();
    send("password_put", { id: l?.id ?? null, site: site.value, user: user.value, secret: secret.value || null });
    if (l || site.value.trim() && secret.value) vaultEdit = null;
  };
  form.onkeydown = e => { if (e.key === "Escape") { e.stopPropagation(); vaultEdit = null; drawVault(); } };
  for (const b of form.querySelectorAll("button:not([type=submit])")) b.type = "button";
  return form;
}

function googlePasswords() {
  const card = el("div", { className: "card options", id: "google-password-import" },
    option(tr("1. Check your Google Account"), tr("Open Google Password Manager and check that you are signed in to the account containing your passwords. Signing in to Google in Dust does not sync its password vault."), button(tr("Open Google Password Manager"), () => send("open", { url: "https://passwords.google.com/" }))),
    option(tr("2. Export from Chrome"), tr("In Chrome, use the same Google Account. Paste the address below into Chrome's address bar. Under Export passwords, choose Download file, confirm your identity if asked, and save the CSV in Downloads. Keep the file name shown by Chrome."), button(tr("Copy Chrome settings address"), () => send("passwords_chrome_path"))),
    el("p", {}, el("code", { dir: "ltr", textContent: "chrome://password-manager/settings" })),
    option(tr("3. Choose your exported file"), tr("Choose file opens your Windows Downloads folder. Select the CSV you just saved and click Open. If you saved it elsewhere, browse to that folder in the same window. No file is read until you choose it."), button(tr("Choose file"), () => send("passwords_import"))),
    el("p", { textContent: tr("Imported passwords stay in this Dust profile on this computer. Existing passwords are kept. This is a one-time copy, not Google sync. A CSV contains readable passwords: delete it after importing and do not send it to anyone.") }));
  return el("details", { className: "vault-import", open: !logins.length }, el("summary", { textContent: tr("Import passwords from Google") }), card);
}

const siteKey = login => login.group || login.host;
const sortAccounts = accounts => [...accounts].sort((a, b) => a.user.localeCompare(b.user, undefined, { numeric: true, sensitivity: "base" }) || a.host.localeCompare(b.host) || a.id - b.id);
function openVaultSite(site) {
  vaultSite = site;
  vaultSiteWords = "";
  vaultEdit = null;
  drawVault();
  toTop();
  $("vault-site-back")?.focus();
}
function backToVaultSites() {
  const before = vaultSite;
  vaultSite = null;
  vaultSiteWords = "";
  vaultEdit = null;
  drawVault();
  [...document.querySelectorAll(".vault-site")].find(b => b.dataset.site === before)?.focus();
}
function websiteRow(site, accounts) {
  const row = button("", () => openVaultSite(site), "vault-site");
  row.dataset.site = site;
  const names = [...new Set(sortAccounts(accounts).map(l => l.user || tr("No name")))];
  row.append(faceOf({ ...accounts[0], host: site }),
    el("span", { className: "vault-site-words" }, el("b", { dir: "ltr", textContent: site }), el("small", { dir: "auto", textContent: names.slice(0, 2).join(" · ") })),
    el("span", { className: "vault-site-count", textContent: tr("Accounts: {0}", accounts.length) }),
    el("span", { className: "vault-site-arrow", ariaHidden: "true", textContent: "›" }));
  return row;
}
function vaultSiteDetails() {
  const accounts = sortAccounts(logins.filter(l => siteKey(l) === vaultSite));
  const back = button(tr("Back to websites"), backToVaultSites, "quiet"); back.id = "vault-site-back";
  const find = el("input", { id: "vault-site-find", className: "box", type: "search", placeholder: tr("Search accounts on this website"), ariaLabel: tr("Search accounts on this website"), value: vaultSiteWords, autocomplete: "off", spellcheck: false });
  const rows = el("div", { className: "vault-site-accounts", id: "logins" });
  const fill = () => {
    const words = vaultSiteWords.toLowerCase().trim();
    const found = accounts.filter(l => `${l.host} ${l.user}`.toLowerCase().includes(words));
    rows.replaceChildren(...found.map(l => loginRow(l)), ...(found.length ? [] : [nothing("\uE721", tr("Nothing found."))]));
  };
  find.oninput = () => { vaultSiteWords = find.value; fill(); };
  fill();
  const content = el("section", { className: "vault-site-details", ariaLabel: vaultSite },
    back, el("div", { className: "vault-site-heading" }, faceOf({ ...accounts[0], host: vaultSite }),
      el("div", {}, el("h2", { dir: "ltr", textContent: vaultSite }), el("p", { textContent: tr("Accounts: {0}", accounts.length) }))),
    el("p", { className: "vault-site-note", textContent: tr("Each account keeps its own sign-in address. Choose Show to unlock a password.") }),
    el("div", { className: "vault-tools" }, find), rows);
  content.onkeydown = e => { if (e.key === "Escape" && vaultEdit === null) { e.stopPropagation(); backToVaultSites(); } };
  return [content];
}

function vaultList() {
  if (vaultSite) return vaultSiteDetails();
  const find = el("input", { id: "vault-find", className: "box", type: "search", placeholder: tr("Search passwords"), ariaLabel: tr("Search passwords"), value: vaultWords, autocomplete: "off", spellcheck: false });
  const add = button(tr("Add"), () => { vaultEdit = "new"; drawVault(); document.querySelector(".login-edit input")?.focus(); }, "primary");
  const rows = el("div", { id: "logins" });
  const fill = () => {
    const words = vaultWords.toLowerCase().trim(), groups = new Map();
    for (const login of logins) {
      const key = siteKey(login);
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(login);
    }
    const found = [...groups].filter(([site, accounts]) => `${site} ${accounts.map(l => `${l.host} ${l.user}`).join(" ")}`.toLowerCase().includes(words)).sort(([a], [b]) => a.localeCompare(b));
    rows.replaceChildren(...found.map(([site, accounts]) => websiteRow(site, accounts)), ...(found.length ? [] : [nothing(words ? "\uE721" : "\uE72E", words ? tr("Nothing found.") : tr("No passwords yet. Sign in to a site, and Dust offers to remember it."))]));
  };
  find.oninput = () => { vaultWords = find.value; fill(); };
  fill();
  return [googlePasswords(), el("div", { className: "vault-tools" }, find, add), ...(vaultEdit === "new" ? [editLogin(null)] : []), rows, el("h2", { textContent: tr("Passkeys") }),
    el("div", { className: "card options" }, option(tr("Passkeys are kept by Windows"), tr("Sites can use them in Dust with your face, finger or PIN. Windows makes and keeps them, so they are listed and deleted there."), button(tr("Open in Windows"), () => send("passkeys_open"))))];
}

function vaultCheckup() {
  const of = id => logins.find(l => l.id === id), parts = [];
  parts.push(el("div", { className: "card options" },
    option(tr("Weak and reused passwords"), tr("Looked for on this computer only. Nothing is sent."), button(checkup ? tr("Check again") : tr("Check"), () => send("passwords_check"), checkup ? "" : "primary")),
    option(tr("Passwords from known leaks"), tr("Asks Have I Been Pwned. It gets the first 5 of 40 characters of a fingerprint, which many passwords share, and never a password, name or site."), Object.assign(button(leaks === "asking" ? tr("One moment") : leaks ? tr("Check again") : tr("Check"), () => { leaks = "asking"; drawVault(); send("passwords_leaks"); setTimeout(() => { if (leaks === "asking") { leaks = null; drawVault(); } }, 90000); }), { disabled: leaks === "asking", id: "leaks-go" }))));
  const group = (title, text, rows) => parts.push(el("h2", { textContent: title }), el("p", { textContent: text }), ...rows);
  const found = Array.isArray(leaks) ? leaks : null;
  if (leaks === "failed") parts.push(el("p", { className: "warn", role: "alert", textContent: tr("The list of leaks couldn't be reached. Try again later.") }));
  if (found) group(tr("Leaked: {0}", found.length), found.length ? tr("Change these first. Others know them.") : tr("None of your passwords is on the list."), found.map(of).filter(Boolean).map(l => loginRow(l, tr("Leaked"))));
  if (checkup) {
    group(tr("Reused: {0}", checkup.reused.flat().length), checkup.reused.length ? tr("If one of these sites is broken into, the others are open too.") : tr("Every account has its own password."), checkup.reused.map(g => el("div", { className: "card same" }, ...g.map(of).filter(Boolean).map(l => loginRow(l, tr("Same password"))))));
    group(tr("Weak: {0}", checkup.weak.length), checkup.weak.length ? tr("These are quick to guess.") : tr("None of them is easy to guess."), checkup.weak.map(of).filter(Boolean).map(l => loginRow(l, tr("Weak"))));
  }
  return parts;
}

function vaultSettings() {
  const on = (label, text, read, name) => option(label, text, toggle(label, read(state.settings), e => send(name, { on: e.target.checked })));
  const lock = el("input", { className: "box", type: "password", placeholder: tr("Password for the file"), ariaLabel: tr("Password for the file"), autocomplete: "off" }); lock.id = "vault-lock";
  const out = button(tr("Export"), () => { send("passwords_export", { secret: lock.value }); lock.value = ""; out.disabled = true; });
  out.disabled = true;
  lock.oninput = () => { out.disabled = [...lock.value].length < 8; };
  const parts = [googlePasswords(), el("div", { className: "card options" },
    on(tr("Offer to save passwords"), tr("Dust asks after you have signed in. Click the box on a site to choose a saved account."), s => s.passwords, "set_passwords"),
    on(tr("Ask Windows before filling in"), tr("With your face, finger or PIN. It asks again after three minutes."), s => s.fill_asks, "set_fill_asks"),
    option(tr("Bring in passwords"), tr("A CSV file from another browser, or a locked file from Dust."), button(tr("Choose file"), () => send("passwords_import"))),
    option(tr("Export to a locked file"), tr("Encrypted with the password you give it, at least 8 characters. Dust never writes passwords to a file that anyone can read."), [lock, out]),
    option(tr("Delete all saved passwords"), "", button(tr("Delete all"), () => send("forget_passwords"))))];
  if (unlocking) {
    const key = el("input", { className: "box", type: "password", ariaLabel: tr("Password for the file"), placeholder: tr("Password for the file"), autocomplete: "off" }); key.id = "vault-key";
    const form = el("form", { className: "card unlock" }, el("b", { textContent: tr("This file is locked") }), key, el("button", { type: "submit", className: "primary", textContent: tr("Open") }));
    form.onsubmit = e => { e.preventDefault(); send("passwords_unlock", { secret: key.value }); key.value = ""; };
    parts.unshift(form);
  }
  if (neverAsked.length) parts.push(el("h2", { textContent: tr("Never asked about") }), el("div", { className: "card options" }, ...neverAsked.map(site => option(site.replace(/^https?:\/\//, ""), "", button(tr("Ask again"), () => send("passwords_again", { site }))))));
  return parts;
}

function heardVault(data) {
  if (data.type === "made") {
    const secret = $("vault-secret");
    if (secret) { secret.value = data.text; secret.type = "text"; }
    return;
  }
  if (data.type === "checkup") checkup = { weak: data.weak, reused: data.reused };
  if (data.type === "leaks") leaks = data.found ?? "failed";
  if (data.type === "locked") { unlocking = true; vaultAt = "settings"; }
  drawVault();
  if (data.type === "locked") $("vault-key")?.focus();
}
