// Writes one watched install with made-up data, so nobody's real PC ends up in a picture.
//   node docs/make-example.mjs FOLDER
//   node app/tests/window.mjs target/release/residue-app.exe --folder FOLDER --example --pictures FOLDER
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const folder = process.argv[2];
mkdirSync(folder, { recursive: true });
const entry = (area, id, name, detail = {}, more = {}) => ({ area, id, name, detail, ...more });
const many = Array.from({ length: 1480 }, (_, i) => entry("service", `contoso${i}`, `Contoso Service ${i}`, { command: `C:\\Program Files\\Contoso\\${i}.exe`, start: "on demand" }));
const snapshot = (time, items, installer) => JSON.stringify({ format: "residue-snapshot-1", taken: `2026-01-15 at ${time}`, admin: true, unread: {}, skipped: {}, items: [...many, ...items], installer });
const before = [
  entry("service", "ContosoUpdate", "Contoso Mail Updater", { command: "C:\\Program Files\\Contoso Mail\\update.exe", start: "on demand" }),
  entry("startup", "old", "Old Chat App", { command: "C:\\Program Files\\OldChat\\chat.exe" }),
];
const after = [
  entry("service", "ContosoUpdate", "Contoso Mail Updater", { command: "C:\\Program Files\\Contoso Mail\\update.exe", start: "automatic" }),
  entry("program", "p", "Free Video Converter", { version: "4.1", publisher: "Example Soft" }, { folder: "C:\\Program Files\\VideoConverter" }),
  entry("startup", "s", "VideoConverterTray", { command: "C:\\Program Files\\VideoConverter\\tray.exe", where: "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run" }),
  entry("task", "t", "VideoConverter\\Sync", { command: "powershell.exe -WindowStyle Hidden -File C:\\Users\\Public\\sync.ps1", triggers: "Logon", hidden: true }),
  entry("defender", "d", "C:\\Users\\Public", { kind: "path" }),
  entry("firewall", "f", "Video Converter", { command: "C:\\Program Files\\VideoConverter\\app.exe", ports: "any", from: "anywhere" }),
];
writeFileSync(join(folder, "FreeVideoConverter-setup-20260115-100211-before.json"), snapshot("10:02:11", before));
writeFileSync(join(folder, "FreeVideoConverter-setup-20260115-100211-after.json"), snapshot("10:09:47", after, { file: "FreeVideoConverter-setup.exe", product: "Free Video Converter", company: "Example Soft", signer: "" }));
