// Opens the real window and uses it like a person would. Needs Node 22 or newer and nothing else.
//   node app/tests/window.mjs PATH-TO-EXE [--pictures FOLDER] [--dark] [--installer FILE]
// It uses a temporary folder for snapshots and closes only the window it opened.
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync, existsSync, readdirSync, copyFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

const [exe, ...rest] = process.argv.slice(2);
const option = (name) => (rest.includes(name) ? rest[rest.indexOf(name) + 1] : "");
const pictures = option("--pictures");
const installer = option("--installer");
const folder = option("--folder") || mkdtempSync(join(tmpdir(), "residue-window-"));
const profile = mkdtempSync(join(tmpdir(), "residue-profile-"));
if (pictures) mkdirSync(pictures, { recursive: true });
const port = 9300 + (process.pid % 500);
const pause = (ms) => new Promise((done) => setTimeout(done, ms));

// WebView2 ignores the variables below in a program with administrator rights, as on GitHub's machines. There, a policy does the same.
if (process.env.GITHUB_ACTIONS) {
  for (const hive of ["HKLM", "HKCU"]) {
    spawnSync("reg", ["add", `${hive}\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments`, "/v", basename(exe), "/d", `--remote-debugging-port=${port}`, "/f"]);
  }
}
const app = spawn(resolve(exe), ["--elevated"], {
  env: { ...process.env, RESIDUE_FOLDER: folder, WEBVIEW2_USER_DATA_FOLDER: profile, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
});
let failed = 0;
let socket;
try {
  let target;
  for (let i = 0; i < 200 && !target; i++) {
    await pause(150);
    target = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).then((all) => all.find((t) => t.type === "page"), () => undefined);
  }
  if (!target) {
    const look = `Get-Process -Id ${app.pid} | Select-Object Id, MainWindowTitle, MainWindowHandle, Responding | Format-List; Get-CimInstance Win32_Process -Filter "name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'residue' } | Select-Object -First 2 | ForEach-Object { $_.CommandLine }`;
    console.log(`The program ${app.exitCode === null ? "is running" : `ended with ${app.exitCode}`}. ${spawnSync("powershell", ["-NoProfile", "-Command", look], { encoding: "utf8" }).stdout}`);
    throw new Error("the window cannot be reached");
  }
  socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((done, fail) => { socket.onopen = done; socket.onerror = fail; });
  let id = 0;
  const waiting = new Map();
  const problems = [];
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) { waiting.get(m.id)?.(m); waiting.delete(m.id); }
    if (m.method === "Runtime.exceptionThrown") problems.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text);
    if (m.method === "Log.entryAdded" && m.params.entry.level === "error") problems.push(m.params.entry.text);
  };
  const send = (method, params = {}) => new Promise((done) => { waiting.set(++id, done); socket.send(JSON.stringify({ id, method, params })); });
  await send("Runtime.enable");
  await send("Log.enable");
  const js = async (code) => {
    const r = (await send("Runtime.evaluate", { expression: code, awaitPromise: true, returnByValue: true, userGesture: true })).result;
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const until = async (code, what, seconds = 90) => {
    for (const end = Date.now() + seconds * 1000; Date.now() < end; await pause(100)) if (await js(code)) return;
    throw new Error(`waited too long for: ${what}`);
  };
  const on = (page) => `!document.getElementById("${page}").hidden`;
  const click = (id) => js(`document.getElementById("${id}").click()`);
  const picture = async (name) => {
    if (!pictures) return;
    await pause(700);
    const shot = await send("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(pictures, `${name}.png`), Buffer.from(shot.result.data, "base64"));
  };
  const test = async (name, job) => {
    const start = Date.now();
    try { await job(); console.log(`ok    ${name} (${((Date.now() - start) / 1000).toFixed(1)} s)`); }
    catch (e) { failed++; console.log(`FAIL  ${name}: ${e.message}`); }
  };
  const same = (a, b, what = "") => { if (a !== b) throw new Error(`${what} expected ${JSON.stringify(b)}, got ${JSON.stringify(a)}`); };
  const fits = () => js(`[...document.querySelectorAll("h1,h2,p,button,strong,small,span")].filter(e => e.offsetParent && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== "inline" && getComputedStyle(e).textOverflow !== "ellipsis").map(e => e.id || e.textContent.slice(0, 40)).join("; ")`);

  await test("the start page opens", async () => {
    await until(`typeof facts === "object" && !!facts.version && ${on("home")}`, "the start page", 15);
    if (rest.includes("--dark")) await js(`settings.theme = "dark"; theme()`);
    else if (pictures) await js(`settings.theme = "light"; theme()`);
    same(await fits(), "", "cut off text:");
    await picture("home-first");
  });
  if (rest.includes("--example")) {
    await test("the example opens", async () => {
      await js(`[...document.querySelectorAll("#installs button")].find(b => b.textContent === "Open").click()`);
      await until(on("result"), "the example", 20);
      await js(`document.querySelector(".item > button").click()`);
      await until(`!!document.querySelector(".body.open .inner")`, "the details", 10);
      same(await fits(), "", "cut off text:");
      await picture("example");
    });
  } else {
  await test("a check shows its progress and a result", async () => {
    await click("check");
    await until(on("busy"), "the progress", 5);
    await until(`document.querySelector(".bar").getAttribute("aria-valuenow") > 40`, "progress", 60);
    await picture("busy");
    await until(on("result"), "the result");
    same(await js(`document.getElementById("result-title").textContent`), "What's on this PC");
    if ((await js(`result.total`)) < 200) throw new Error("hardly anything was read");
    same(await fits(), "", "cut off text:");
    await picture("result");
  });
  await test("an entry opens and explains itself", async () => {
    const first = `document.querySelector(".item:not([hidden]) > button")`;
    await js(`${first}.click()`);
    await until(`!!document.querySelector(".body.open .inner")`, "the details", 10);
    if (!(await js(`document.querySelector(".body.open .inner").textContent.length > 80`))) throw new Error("no explanation");
    await picture("details");
  });
  await test("the search finds names inside the long lists", async () => {
    await js(`{ const f = document.getElementById("find"); f.value = "event log"; f.dispatchEvent(new Event("input")); }`);
    await until(`result.searchable && [...document.querySelectorAll(".item")].some(i => i.hidden)`, "the search", 10);
    if (!(await js(`[...document.querySelectorAll(".item")].some(i => !i.hidden)`))) throw new Error("nothing was found");
    await js(`{ const f = document.getElementById("find"); f.value = "no such name here"; f.dispatchEvent(new Event("input")); }`);
    await until(`!!document.querySelector(".nothing.search")`, "the empty answer", 5);
    await js(`{ const f = document.getElementById("find"); f.value = ""; f.dispatchEvent(new Event("input")); }`);
    await until(`!document.querySelector(".nothing.search")`, "the whole list", 5);
  });
  await test("something can be marked as known, and back", async () => {
    const at = await js(`result.rows.findIndex(r => r.level !== "info" && !r.list)`);
    if (at < 0) return;
    const name = await js(`result.rows[${at}].name`);
    const mark = async (i, known) => js(`invoke("know", { index: ${i}, known: ${known} }).then(open)`);
    await mark(at, true);
    if (!(await js(`!!document.querySelector(".group.known")`))) throw new Error("it did not move");
    await mark(at, false);
    if (await js(`!!document.querySelector(".group.known")`)) throw new Error("it did not come back");
    same(await js(`result.rows[${at}].name`), name);
  });
  await test("the copy for sharing has no user name", async () => {
    await click("share");
    await until(`document.getElementById("share-box").open`, "the copy", 15);
    const text = await js(`document.getElementById("share-text").value`);
    const user = process.env.USERNAME.toLowerCase();
    if (!text.startsWith("Residue ")) throw new Error("the copy is empty");
    if (!["user", "admin", "administrator"].includes(user) && text.toLowerCase().includes(user)) throw new Error("the user name is in it");
    await picture("share");
    await js(`document.getElementById("share-box").close()`);
  });
  await test("the settings open", async () => {
    await click("settings");
    await picture("settings");
    same(await fits(), "", "cut off text:");
    await js(`document.getElementById("settings-box").close()`);
  });
  await test("the start page remembers the check", async () => {
    await click("back");
    await until(`${on("home")} && !!facts.last_check`, "the start page", 10);
    await picture("home");
  });
  if (installer) {
    await test("an install is watched from start to finish", async () => {
      await js(`plan(${JSON.stringify(resolve(installer))})`);
      await until(on("plan"), "the plan", 15);
      await picture("plan");
      await click("begin");
      await until(on("waiting"), "the installer", 90);
      await picture("waiting");
      await until(`!document.getElementById("waiting-state").classList.contains("open")`, "the installer to close", 120);
      await click("finished");
      await until(on("result"), "the changes");
      console.log("      " + (await js(`result.heading + ": " + result.groups.map(g => g.title + " " + g.findings.length).join(", ")`)));
      await picture("install");
      await click("back");
      await until(`document.querySelectorAll("#installs li").length > 0`, "the saved install", 10);
      await picture("home-installs");
      await js(`[...document.querySelectorAll("#installs button")].find(b => b.textContent === "Leftovers").click()`);
      await until(on("result"), "the leftovers");
      console.log("      " + (await js(`result.heading + ": " + result.rows.length + " entries. " + (result.warnings[0] || "")`)));
      await picture("leftovers");
    });
  }
  }
  await test("everything fits in the smallest window", async () => {
    await send("Emulation.setDeviceMetricsOverride", { width: 860, height: 580, deviceScaleFactor: 1, mobile: false });
    await pause(300);
    same(await fits(), "", "cut off text:");
    same(await js(`document.documentElement.scrollWidth > innerWidth`), false, "sideways scrolling:");
    if (await js(on("home"))) same(await js(`document.querySelector("figcaption").getBoundingClientRect().bottom <= document.querySelector(".lower").getBoundingClientRect().top`), true, "the caption above the next part:");
    await picture(rest.includes("--example") ? "small-result" : "small-home");
    await send("Emulation.clearDeviceMetricsOverride");
  });
  await test("nothing went wrong in the background", async () => same(problems.join(" | "), ""));
} catch (e) {
  failed++;
  console.log(`FAIL  ${e.message}`);
} finally {
  socket?.close();
  app.kill();
  await pause(800);
  for (const dir of option("--folder") ? [profile] : [profile, folder]) { try { rmSync(dir, { recursive: true, force: true, maxRetries: 5 }); } catch { /* WebView2 may need a moment longer */ } }
}
console.log(failed ? `${failed} failed` : "All window tests passed");
process.exit(failed ? 1 : 0);
