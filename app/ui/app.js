// The window of Residue. Text from other programs is always put in with textContent, never as markup.
"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const shell = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);
const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((c) => c !== null && c !== undefined && c !== ""));
  return node;
};
const count = (n, one, many) => `${n.toLocaleString("en")} ${n === 1 ? one : many}`;
const fields = { home: new Field($("home-field")), busy: new Field($("busy-field")), result: new Field($("result-field")) };

let facts = {};      // what the start page knows
let page = "home";
let result = null;   // the result on screen
let current = "";    // the install that is being watched or shown
let polling = 0;

// ---------------------------------------------------------------- Moving around

function show(next) {
  const change = () => {
    document.querySelectorAll(".page").forEach((p) => (p.hidden = p.id !== next));
    $("back").hidden = next === "home" || next === "busy";
    $("settings").disabled = next === "busy";
    page = next;
  };
  if (next === page || !document.startViewTransition || document.hidden) change();
  else document.startViewTransition(change);
}
let toastTimer;
function toast(text) {
  $("toast").textContent = text;
  $("toast").classList.add("on");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $("toast").classList.remove("on"), Math.max(3500, text.length * 70));
}
// Runs something that may fail. Tells people why, in the engine's own words.
async function attempt(job) {
  try { return await job(); } catch (e) { toast(String(e && e.message ? e.message : e)); return undefined; }
}
function ask(text, yes) {
  $("ask-text").textContent = text;
  $("ask-yes").textContent = yes;
  $("ask").returnValue = "no";
  $("ask").showModal();
  return new Promise((done) => $("ask").addEventListener("close", () => done($("ask").returnValue === "yes"), { once: true }));
}

// ---------------------------------------------------------------- Start page

async function home() {
  clearInterval(polling);
  facts = await invoke("start");
  const last = facts.last_check;
  const caption = $("home-caption");
  caption.replaceChildren();
  if (last) {
    const level = (name, n) => Array.from({ length: n }, () => ({ level: name }));
    fields.home.set(last.total, [...level("high", last.high), ...level("notice", last.notice)]);
    const found = [last.high ? count(last.high, "thing to look at closely", "things to look at closely") : "nothing to look at closely", last.notice ? count(last.notice, "worth knowing", "worth knowing") : ""].filter(Boolean).join(", ");
    caption.append(el("b", { textContent: `${last.total.toLocaleString("en")} entries: ` }), `${found}. Last check: ${last.when}.`);
    $("home-field").setAttribute("aria-label", caption.textContent);
  } else {
    fields.home.set(1200, [], 0.06);
    caption.textContent = "Every square will stand for one entry on your PC. The ones that stand out get a colour.";
    $("home-field").setAttribute("aria-label", "An empty field of squares");
  }
  installs(facts.installs);
  show("home");
  if (facts.given) plan(facts.given);
}
function installs(list) {
  $("no-installs").hidden = list.length > 0;
  $("installs").replaceChildren(...list.map((i) => {
    const button = (text, action, title = "") => el("button", { textContent: text, title, onclick: action });
    const remove = el("button", { className: "icon", title: "Remove from this list", onclick: async () => {
      if (!(await ask(`Remove "${i.title}" from this list? This deletes Residue's notes about the install, not the program. Residue can't check its leftovers afterwards.`, "Remove"))) return;
      const rest = await attempt(() => invoke("forget_install", { name: i.name }));
      if (rest) installs(rest);
    } });
    remove.setAttribute("aria-label", `Remove ${i.title} from this list`);
    remove.append($("close").firstElementChild.cloneNode(true));
    return el("li", {},
      el("div", {}, el("strong", { textContent: i.title, title: i.name }), el("span", { className: "quiet", textContent: i.unfinished ? `Not compared yet, ${i.date}` : i.date })),
      ...(i.unfinished
        ? [button("Finish comparing", () => work("Looking for changes", () => invoke("finish_install", { name: i.name }), i.name))]
        : [button("Open", () => work("Opening", () => invoke("open_install", { name: i.name }), i.name)), button("Leftovers", () => leftovers(i.name), "See what it left behind after you uninstalled it")]),
      remove);
  }));
}

// ---------------------------------------------------------------- Working

// How much of the whole each stage takes, roughly.
const STAGES = { read: ["Places", 0, 0.2], files: ["Files", 0.2, 0.2], signatures: ["Who made them", 0.4, 0.6] };
function stage(name, label, done, total) {
  if (!STAGES[name]) return;
  const names = Object.keys(STAGES);
  const [, from, size] = STAGES[name];
  const fraction = from + size * (total ? done / total : 1);
  fields.busy.fill(fraction);
  document.querySelector(".bar i").style.transform = `scaleX(${fraction})`;
  document.querySelector(".bar").setAttribute("aria-valuenow", Math.round(fraction * 100));
  $("stages").childNodes.forEach((li, i) => (li.className = i < names.indexOf(name) ? "done" : i === names.indexOf(name) ? "now" : ""));
  $("busy-now").textContent = label;
}
function busy(title) {
  $("busy-title").textContent = title;
  $("busy-now").textContent = "";
  $("stages").replaceChildren(...Object.values(STAGES).map(([text]) => el("li", { textContent: text })));
  document.querySelector(".bar i").style.transform = "scaleX(0)";
  fields.busy.set((facts.last_check && facts.last_check.total) || 1800, [], 0);
  show("busy");
}
async function work(title, job, name = "") {
  busy(title);
  const view = await attempt(job);
  if (!view) return home();
  current = name;
  open(view);
}
const checkPc = () => work("Checking your PC", () => invoke("check", { deep: settings.deep }));
const leftovers = (name) => work("Looking for leftovers", () => invoke("check_leftovers", { name }), name);

// ---------------------------------------------------------------- Watching an install

async function plan(path) {
  if (page === "busy" || page === "waiting") return toast("Finish what Residue is doing first.");
  const p = await attempt(() => invoke("plan_install", { path }));
  if (!p) return;
  facts.installer = p.about.product || p.about.file;
  $("plan-title").textContent = `Watch ${facts.installer}`;
  $("plan-signer").textContent = p.about.signer ? `Signed by ${p.about.signer}` : "Not signed, so Windows cannot confirm who made it";
  $("plan-signer").classList.toggle("unknown", !p.about.signer);
  $("plan-path").textContent = p.path;
  show("plan");
  $("begin").focus();
}
async function begin() {
  busy("Noting what is on your PC");
  const name = await attempt(() => invoke("begin_install", { deep: settings.deep }));
  if (!name) return home();
  current = name;
  $("waiting-title").textContent = `Now install ${facts.installer}`;
  show("waiting");
  const look = async () => {
    const open = await invoke("installer_open");
    $("waiting-state").classList.toggle("open", open);
    $("waiting-state").lastElementChild.textContent = open ? "The installer is open" : "The installer has closed, or its next window belongs to another program";
  };
  look();
  clearInterval(polling);
  polling = setInterval(look, 1000);
}
async function finish() {
  if ((await invoke("installer_open")) && !(await ask("The installer still seems to be open. Changes it makes from now on would be missed.", "Compare anyway"))) return;
  clearInterval(polling);
  work("Looking for changes", () => invoke("finish_install", { name: current }), current);
}

// ---------------------------------------------------------------- Results

// In a comparison everything listed is a change, so nothing is left grey. In a check, only what is new gets the blue.
const plain = (key) => (result.mode === "check" ? key === "new" ? "new" : "" : "new");
const look = (row, key) => (row.level === "info" ? plain(key) : row.level);
const tone = (key) => (["high", "notice"].includes(key) ? key : plain(key));
function open(view) {
  result = view;
  $("result-title").textContent = view.heading;
  $("result-when").textContent = view.when;
  $("result-intro").textContent = view.intro;
  $("leftovers").hidden = view.mode !== "changes" || !current;
  $("find").value = "";
  document.querySelector(".find").hidden = !view.rows.length;

  const marks = view.groups.flatMap((g) => (["other", "known"].includes(g.key) && view.mode === "check" ? [] : g.findings.map((i) => ({ level: look(view.rows[i], g.key) || "cell", row: i, title: view.rows[i].name }))));
  fields.result.set(view.total, marks);
  fields.result.pick = (row) => reveal(row);
  $("result-field").setAttribute("aria-label", `${count(view.total, "entry", "entries")} read, ${marks.length} of them listed here`);

  const size = (g) => g.findings.length;
  $("legend").replaceChildren(...view.groups.map((g) => {
    const b = el("button", { onclick: () => $("group-" + g.key).scrollIntoView({ behavior: "smooth" }) }, el("i", { className: `mark ${tone(g.key)}` }), g.title, el("b", { textContent: size(g).toLocaleString("en") }));
    return b;
  }));
  $("notes").hidden = !view.warnings.length;
  // After an uninstall they can say that the program is still there, which matters most.
  $("notes").open = view.mode === "leftovers";
  $("notes").firstElementChild.textContent = count(view.warnings.length, "note about this result", "notes about this result");
  $("notes").lastElementChild.replaceChildren(...view.warnings.map((w) => el("li", { textContent: w })));

  $("groups").replaceChildren(...view.groups.map((g) => {
    const section = el("section", { className: `group ${g.key}`, id: "group-" + g.key },
      el("h2", {}, el("i", { className: `mark ${tone(g.key)}` }), g.title, el("span", { textContent: size(g).toLocaleString("en") })),
      g.about ? el("p", { className: "quiet", textContent: g.about }) : null);
    section.append(...g.findings.map((i) => item(i, g.key)));
    return section;
  }));
  if (!view.rows.length) $("groups").append(el("p", { className: "nothing", textContent: view.nothing }));
  document.querySelector(".list").scrollTop = 0;
  show("result");
}
function item(index, key) {
  const row = result.rows[index];
  const arrow = el("span");
  arrow.innerHTML = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="m6 3.500 4.500 4.500L6 12.500"/></svg>';
  const about = [`${row.label}, ${row.status}`, row.publisher && `signed by ${row.publisher}`].filter(Boolean).join(" · ");
  const head = el("button", { type: "button" },
    el("i", { className: `mark ${look(row, key)}` }), el("strong", { textContent: row.list ? row.label : row.name }), arrow.firstChild,
    el("small", { textContent: row.list ? `${row.name}, ${row.status}` : about }),
    row.clue && !row.familiar ? el("small", { className: "clue", textContent: row.clue }) : null,
    row.note ? el("small", { textContent: row.note }) : null);
  head.setAttribute("aria-expanded", "false");
  const body = el("div", { className: "body" }, el("div"));
  body.inert = true;
  const box = el("div", { className: `item ${look(row, key)}`, id: "item-" + index }, head, body);
  head.onclick = async () => {
    const opening = head.getAttribute("aria-expanded") !== "true";
    if (opening && !body.firstChild.firstChild) {
      const d = await attempt(() => invoke("details", { index }));
      if (!d) return;
      body.firstChild.append(inside(index, d));
    }
    head.setAttribute("aria-expanded", opening);
    body.inert = !opening;
    body.getBoundingClientRect();
    body.classList.toggle("open", opening);
  };
  box.text = [row.name, row.label, row.publisher].join(" ").toLowerCase();
  return box;
}
function inside(index, d) {
  const p = (title, text) => el("p", {}, title ? el("strong", { textContent: title + " " }) : null, text);
  const buttons = d.actions.map((a, i) => el("button", { textContent: a.label, title: a.tip, onclick: () => attempt(() => invoke("act", { index, action: i })) }));
  if (d.can_mark) {
    buttons.push(el("button", { textContent: d.familiar ? "Point this out again" : "I know this one", title: d.familiar ? "Later checks list it normally again" : "Later checks list it under \"You know these\" until something about it changes", onclick: async () => {
      const view = await attempt(() => invoke("know", { index, known: !d.familiar }));
      if (!view) return;
      const top = document.querySelector(".list").scrollTop;
      open(view);
      document.querySelector(".list").scrollTop = top;
      toast(d.familiar ? "Residue points this out again." : "Moved to \"You know these\". It comes back if something about it changes.");
    } }));
  }
  const technique = d.attack ? el("p", { className: "quiet" }, "When attackers use this place, MITRE ATT&CK calls it ", el("button", { className: "link", textContent: d.attack, onclick: () => attempt(() => invoke("explain_technique", { index })) }), ".") : null;
  const list = result.rows[index].list;
  return el("div", { className: "inner" },
    d.clues.length ? el("ul", { className: "clues" }, ...d.clues.map((c) => el("li", { textContent: c }))) : null,
    d.known ? p("", d.known) : null,
    d.removed ? p("", "This was there before and is gone now.") : p("", `${d.what} ${d.why}`),
    d.link === null ? null : p(`Link to ${d.program}:`, d.link || "none found. That doesn't make it harmless."),
    d.lines.length ? el("pre", { textContent: d.lines.join("\n"), tabIndex: 0 }) : null,
    d.undo && !list ? p("If you don't want it:", d.undo) : null,
    buttons.length ? el("div", { className: "row" }, ...buttons) : null,
    technique);
}
function reveal(index) {
  const box = $("item-" + index);
  if (!box) return;
  $("find").value = "";
  filter();
  if (box.firstChild.getAttribute("aria-expanded") !== "true") box.firstChild.click();
  box.scrollIntoView({ behavior: "smooth", block: "center" });
  box.firstChild.focus({ preventScroll: true });
}
async function filter() {
  const text = $("find").value.trim().toLowerCase();
  // The long lists are searched as well, so their names are fetched once.
  if (text && !result.searchable) {
    result.searchable = true;
    await Promise.all(result.rows.map(async (r, i) => {
      if (!r.list || !$("item-" + i)) return;
      const d = await attempt(() => invoke("details", { index: i }));
      if (d) { $("item-" + i).text += " " + d.lines.join("\n").toLowerCase(); $("item-" + i).lines = d.lines; }
    }));
    if ($("find").value.trim().toLowerCase() !== text) return;
  }
  let any = !result.rows.length;
  for (const section of document.querySelectorAll(".group")) {
    let here = false;
    for (const box of section.querySelectorAll(".item")) {
      box.hidden = !!text && !box.text.includes(text);
      here ||= !box.hidden;
      if (box.lines && box.querySelector("pre")) box.querySelector("pre").textContent = box.lines.filter((l) => l.toLowerCase().includes(text)).join("\n") || box.lines.join("\n");
    }
    section.hidden = !here;
    any ||= here;
  }
  $("groups").querySelector(".nothing.search")?.remove();
  if (!any) $("groups").append(el("p", { className: "nothing search", textContent: `Nothing here has "${$("find").value.trim()}" in its name.` }));
}

// ---------------------------------------------------------------- Settings and copies

const settings = { theme: localStorage.theme || "system", deep: localStorage.deep === "yes" };
const system = matchMedia("(prefers-color-scheme: dark)");
function theme() {
  document.documentElement.dataset.theme = settings.theme === "system" ? (system.matches ? "dark" : "light") : settings.theme;
  Object.values(fields).forEach((f) => f.draw());
}
system.addEventListener("change", theme);
function openSettings() {
  document.querySelector(`[name=theme][value=${settings.theme}]`).checked = true;
  $("deep").checked = settings.deep;
  $("admin").hidden = facts.admin;
  $("admin-text").textContent = facts.admin ? "Residue has them now, so it can see everything it knows about." : "Without them, Windows hides a few things, such as antivirus exceptions.";
  $("folder").textContent = facts.folder;
  $("version").textContent = `Residue ${facts.version}`;
  $("settings-box").showModal();
}
async function share() {
  const text = await attempt(() => invoke("share"));
  if (text === undefined) return;
  $("share-text").value = text;
  $("share-box").showModal();
  $("share-text").scrollTop = 0;
}

// ---------------------------------------------------------------- Buttons and keys

const on = (id, action) => ($(id).onclick = action);
on("check", checkPc);
on("drop", async () => { const path = await attempt(() => invoke("choose_installer")); if (path) plan(path); });
on("begin", begin);
on("plan-cancel", home);
on("finished", finish);
on("leftovers", () => leftovers(current));
on("share", share);
on("page", () => attempt(() => invoke("open_report")));
on("back", async () => {
  if (page === "waiting" && !(await ask("Stop watching this install? You can still finish the comparison later, under \"Saved installs\".", "Stop watching"))) return;
  home();
});
on("settings", openSettings);
on("min", () => shell.minimize());
on("max", () => shell.toggleMaximize());
on("close", () => shell.close());
on("open-folder", () => attempt(() => invoke("open_folder")));
on("project", () => attempt(() => invoke("open_project")));
on("admin", () => attempt(() => invoke("restart_as_admin")));
on("bring", async () => {
  const n = await attempt(() => invoke("bring_in"));
  if (n === undefined || n === null) return;
  toast(n ? `Brought in ${count(n, "install", "installs")}.` : "There were no installs in that folder that are not here already.");
  facts = await invoke("start");
  installs(facts.installs);
});
on("copy", async () => { await navigator.clipboard.writeText($("share-text").value); toast("Copied. Read it once more where you paste it."); });
on("save-copy", () => attempt(() => invoke("open_shared", { text: $("share-text").value })));
$("find").oninput = filter;
$("deep").onchange = (e) => { settings.deep = e.target.checked; localStorage.deep = settings.deep ? "yes" : "no"; };
document.querySelectorAll("[name=theme]").forEach((r) => (r.onchange = () => { settings.theme = localStorage.theme = r.value; theme(); }));
document.addEventListener("keydown", (e) => {
  if (document.querySelector("dialog[open]")) return;
  if (e.key === "Escape") { if ($("find").value && page === "result") { $("find").value = ""; filter(); } else if (!$("back").hidden) $("back").click(); }
  if (e.key === "f" && e.ctrlKey && page === "result") { e.preventDefault(); $("find").focus(); }
  if (e.key === "F5" || (e.key === "r" && e.ctrlKey)) { e.preventDefault(); if (page === "home" || (page === "result" && result.mode === "check")) checkPc(); }
});
document.addEventListener("contextmenu", (e) => { if (!e.target.closest("textarea, input, .inner")) e.preventDefault(); });

listen("step", (e) => stage(...e.payload));
listen("dragging", (e) => ($("over").hidden = !e.payload || page === "busy" || page === "waiting" || !!document.querySelector("dialog[open]")));
listen("dropped", (e) => { $("over").hidden = true; plan(e.payload); });

theme();
home().catch((e) => toast(String(e))).finally(() => requestAnimationFrame(() => invoke("ready")));
