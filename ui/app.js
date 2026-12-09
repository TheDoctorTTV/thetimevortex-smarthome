"use strict";

/* ================================================================ backend */

const TAURI = window.__TAURI__;
const invoke = TAURI ? TAURI.core.invoke : demoInvoke;
const openUrl = (url) =>
  TAURI ? invoke("plugin:opener|open_url", { url }).catch(() => {}) : window.open(url, "_blank");

const THEMES = [
  ["amethyst", "Amethyst"], ["cobalt", "Cobalt"], ["ruby", "Ruby"], ["graphite", "Graphite"],
  ["evergreen", "Evergreen"], ["lagoon", "Lagoon"], ["amber", "Amber"], ["rose", "Rose"],
  ["ember", "Ember"], ["midnight", "Midnight"],
];

// Local protocols this version can talk, as [value, label]. Must match
// PROTOCOLS in src-tauri/src/config.rs. A device's protocol is never guessed
// by the UI: a new device starts with none and the user picks one.
const PROTOCOLS = [["tuya", "Tuya (Smart Life)"]];
const protoName = (p) => PROTOCOLS.find(([v]) => v === p)?.[1].replace(/ \(.*\)$/, "") || p;

const POWER_SVG =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v8"/><path d="M7.05 6.05a7 7 0 1 0 9.9 0"/></svg>';
// US outlet face (two slots + ground), shown in the round badge on each plug tile.
const OUTLET_SVG =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8.5 7v4.5M15.5 7v4.5"/><path d="M10.5 16.5a1.5 1.5 0 0 1 3 0V18h-3z" class="fill"/></svg>';

/* ================================================================ state */

let cfg = { devices: [], settings: {} };
let info = { version: "0.1.0", repo: "", config_dir: "", platform: "" };
const status = {};          // id -> DeviceStatus
const busy = new Set();     // ids with a request in flight
let lastRefresh = null;
let refreshTimer = null;
let scanTimer = null;
let scanning = false;       // a network scan (manual or automatic) is running
let lastScan = 0;           // ms timestamp of the last finished scan
const launchedAt = Date.now();
const FAIL_SCAN_COOLDOWN = 5 * 60 * 1000; // at most one scan-on-failure per 5 min
let consoleTimer = null;
let editingId = null;       // null = closed, "" = new device, else original id
let editMode = false;       // Home tiles open the editor instead of switching

const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const label = (d) => d.name || d.id;

/* ================================================================ helpers */

// Errors arrive as plain text (our Rust commands) or as objects (plugins, the
// browser). String(obj) gives "[object Object]", so pull out the message instead.
function errText(e) {
  if (typeof e === "string") return e;
  if (e?.message) return e.message;
  try { return JSON.stringify(e) ?? String(e); } catch { return String(e); }
}

let toastTimer;
function toast(msg, bad = false) {
  const t = $("#toast");
  t.textContent = msg;
  t.classList.toggle("bad", bad);
  t.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove("show"), bad ? 5000 : 2600);
}

function confirmBox(title, text, yes = "OK") {
  return new Promise((resolve) => {
    $("#modal-title").textContent = title;
    $("#modal-text").textContent = text;
    $("#modal-yes").textContent = yes;
    $("#modal").hidden = false;
    const done = (v) => { $("#modal").hidden = true; resolve(v); };
    $("#modal-yes").onclick = () => done(true);
    $("#modal-no").onclick = () => done(false);
  });
}

async function withSpinner(btn, fn) {
  const html = btn.innerHTML;
  btn.disabled = true;
  btn.innerHTML = `<span class="spin"></span>${html}`;
  try { return await fn(); }
  finally { btn.disabled = false; btn.innerHTML = html; }
}

async function copyText(text, done) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    document.body.append(ta);
    ta.select();
    document.execCommand("copy");
    ta.remove();
  }
  toast(done);
}

const isMobile = () => ["android", "ios"].includes(info.platform);

function ago(date) {
  if (!date) return "Never";
  const s = Math.round((Date.now() - date) / 1000);
  if (s < 10) return "Just now";
  if (s < 60) return `${s} seconds ago`;
  const m = Math.round(s / 60);
  return m === 1 ? "1 minute ago" : m < 60 ? `${m} minutes ago` : date.toLocaleTimeString();
}

/* ================================================================ navigation */

// Pages without a tab of their own, and the tab that stays highlighted for them.
const PARENT_TAB = { settings: "about" };

function showPage(name) {
  const tab = PARENT_TAB[name] || name;
  $$(".tabs .nav-item").forEach((b) => b.classList.toggle("active", b.dataset.page === tab));
  if (name !== "home") setEditMode(false);
  $$(".page").forEach((p) => p.classList.toggle("active", p.id === `page-${name}`));
  clearInterval(consoleTimer);
  if (name === "debug") {
    renderConsole(true);
    renderDebug();
    consoleTimer = setInterval(() => { renderConsole(false); renderDebug(); }, 1500);
  }
  window.scrollTo({ top: 0 });
}

/* ================================================================ home */

function setEditMode(on) {
  editMode = on && cfg.devices.length > 0;
  $("#btn-edit").classList.toggle("active", editMode);
  $("#btn-edit").title = editMode ? "Done editing" : "Edit devices";
  renderHome();
}

function renderHome() {
  const devs = cfg.devices;
  $("#home-empty").hidden = devs.length > 0;
  $("#banner").hidden = devs.length === 0;
  $("#plug-grid").hidden = devs.length === 0;
  $("#home-actions").hidden = devs.length === 0 || editMode;
  $("#edit-hint").hidden = !editMode;
  $("#plug-grid").classList.toggle("editing", editMode);
  const details = cfg.settings.show_details;

  $("#plug-grid").innerHTML = devs.map((d, i) => {
    const st = status[d.id];
    const isBusy = busy.has(d.id);
    const on = st?.on === true;
    const offline = st && !st.online;
    let state;
    if (!st) state = isBusy ? "Checking…" : "Unknown";
    else if (offline) state = "Offline";
    else state = on ? "<b>On</b>" : "Off";
    if (st?.online && st.power != null) state += ` · ${st.power.toFixed(1)} W`;
    const ver = d.protocol === "tuya" ? (st?.version || (d.version !== "auto" ? d.version : "")) : "";
    const meta = details ? [d.ip || "no IP", d.protocol ? `${protoName(d.protocol)}${ver ? " v" + ver : ""}` : null].filter(Boolean).join(" · ") : "";
    // Edit mode: arrows instead of the power button, and what's still missing.
    const missing = !d.protocol ? ["a protocol"] : [d.protocol === "tuya" && !d.key && "local key", !d.ip && "IP address"].filter(Boolean);
    const corner = editMode
      ? `<div class="order">
           <button data-move="-1" data-id="${esc(d.id)}" ${i === 0 ? "disabled" : ""} title="Move earlier">‹</button>
           <button data-move="1" data-id="${esc(d.id)}" ${i === devs.length - 1 ? "disabled" : ""} title="Move later">›</button>
         </div>`
      : `<button class="power ${on ? "on" : ""}" data-id="${esc(d.id)}" ${isBusy ? "disabled" : ""}
           title="${on ? "Turn off" : "Turn on"}">${isBusy ? '<span class="spin"></span>' : POWER_SVG}</button>`;
    const below = editMode
      ? (missing.length ? `<div class="warnline">Needs ${missing.join(" and ")}</div>` : `<div class="meta">Tap to edit</div>`)
      : `${meta ? `<div class="meta">${esc(meta)}</div>` : ""}
         ${offline && st.error ? `<div class="err" title="${esc(st.error)}">${esc(st.error)}</div>` : ""}`;
    return `
      <div class="plug ${on && !editMode ? "on" : ""} ${offline ? "offline" : ""}" data-tile="${esc(d.id)}">
        <div class="plug-top">
          <div class="plug-icon">${OUTLET_SVG}</div>
          ${corner}
        </div>
        <div class="txt">
          <div class="name" title="${esc(label(d))}">${esc(label(d))}</div>
          <div class="state">${state}</div>
          ${below}
        </div>
      </div>`;
  }).join("");

  // Summary
  const known = devs.filter((d) => status[d.id]);
  const online = known.filter((d) => status[d.id].online).length;
  const onCount = known.filter((d) => status[d.id].on === true).length;
  const watts = known.reduce((sum, d) => sum + (status[d.id].on && status[d.id].power ? status[d.id].power : 0), 0);
  const hasPower = known.some((d) => status[d.id].power != null);

  const pill = $("#online-pill");
  pill.classList.remove("ok", "warn", "bad");
  if (!devs.length) pill.lastElementChild.textContent = "No devices";
  else if (!known.length) pill.lastElementChild.textContent = "Checking…";
  else {
    pill.lastElementChild.textContent = online === devs.length ? "Online" : `${online} of ${devs.length} online`;
    pill.classList.add(online === devs.length ? "ok" : online ? "warn" : "bad");
  }

  $("#st-on").textContent = known.length ? `${onCount}/${devs.length}` : "—";
  $("#st-power").textContent = hasPower ? `${watts.toFixed(1)} W` : "—";
  $("#st-refresh").textContent = ago(lastRefresh);
  ["#btn-all-on", "#btn-all-off", "#btn-refresh", "#btn-edit"].forEach((s) => ($(s).disabled = !devs.length));
}

async function refreshOne(id) {
  busy.add(id);
  renderHome();
  try { status[id] = await invoke("device_status", { id }); }
  catch (e) { status[id] = { id, online: false, error: errText(e) }; }
  finally { busy.delete(id); }
  renderHome();
}

async function refreshAll() {
  if (!cfg.devices.length) return;
  await Promise.all(cfg.devices.map((d) => refreshOne(d.id)));
  lastRefresh = new Date();
  await reloadConfig(); // versions may have been detected
  renderHome();
  await scanIfUnreachable();
}

// A saved device that can't be reached has probably been given a new IP by
// the router. Scan once (rate limited) and re-check only the devices that moved.
async function scanIfUnreachable() {
  if (!cfg.settings.scan_on_failure || scanning) return;
  if (Date.now() - lastScan < FAIL_SCAN_COOLDOWN) return;
  const down = cfg.devices.filter((d) => d.key && status[d.id] && !status[d.id].online);
  if (!down.length) return;
  const before = Object.fromEntries(down.map((d) => [d.id, d.ip]));
  const r = await backgroundScan();
  if (!r?.updated) return;
  const moved = cfg.devices.filter((d) => d.id in before && d.ip !== before[d.id]);
  await Promise.all(moved.map((d) => refreshOne(d.id)));
}

// Scan without the results list. Returns the scan result, or null if a scan
// was already running or it failed.
async function backgroundScan() {
  if (scanning) return null;
  scanning = true;
  try {
    const r = await invoke("scan_network");
    cfg = r.config;
    if (r.updated) toast(`Network scan: updated the IP of ${r.updated} device(s)`);
    renderAll();
    return r;
  } catch (e) {
    toast(`Network scan failed: ${errText(e)}`, true);
    return null;
  } finally {
    scanning = false;
    lastScan = Date.now();
  }
}

async function autoScan() {
  if (document.hidden || busy.size) return;
  const r = await backgroundScan();
  if (r?.updated) refreshAll();
}

function scheduleScan() {
  clearInterval(scanTimer);
  scanTimer = null;
  const mins = Number(cfg.settings.auto_scan_interval) || 0;
  if (cfg.settings.auto_scan && mins > 0) scanTimer = setInterval(autoScan, mins * 60 * 1000);
}

async function setPower(id, on) {
  busy.add(id);
  renderHome();
  try {
    const st = await invoke("set_power", { id, on });
    status[id] = st;
    if (!st.online) toast(`${label(cfg.devices.find((d) => d.id === id) || { id })}: ${st.error}`, true);
  } catch (e) {
    toast(errText(e), true);
  } finally {
    busy.delete(id);
    renderHome();
  }
}

async function setAll(on) {
  if (!on && cfg.settings.confirm_all_off) {
    if (!(await confirmBox("Turn everything off?", `This switches off all ${cfg.devices.length} device(s).`, "Turn off"))) return;
  }
  await Promise.all(cfg.devices.map((d) => setPower(d.id, on)));
  lastRefresh = new Date();
  renderHome();
}

/* ================================================================ devices
   Managed from Home: the ＋ sheet (scan / add manually) and the editor pop-up. */

function openAddSheet() {
  $("#add-modal").hidden = false;
}

function closeAddSheet() {
  $("#add-modal").hidden = true;
  $("#scan-results").hidden = true;
  $("#scan-results").innerHTML = "";
}

function openEditor(id) {
  closeAddSheet();
  editingId = id;
  const d = cfg.devices.find((x) => x.id === id) || { protocol: "", name: "", id: "", key: "", ip: "", version: "auto", switch_dp: "" };
  const f = $("#editor");
  // "Choose…" is only offered while nothing is chosen; an unknown protocol
  // (from a newer version's share code) is listed so it isn't lost on Save.
  const opts = [...PROTOCOLS];
  if (d.protocol && !opts.some(([v]) => v === d.protocol)) opts.push([d.protocol, `${d.protocol} (not supported)`]);
  f.protocol.innerHTML = (d.protocol ? "" : `<option value="" disabled>Choose…</option>`) +
    opts.map(([v, n]) => `<option value="${esc(v)}">${esc(n)}</option>`).join("");
  for (const k of ["protocol", "name", "id", "key", "ip", "version", "switch_dp"]) f[k].value = d[k] ?? "";
  if (!d.protocol) f.protocol.selectedIndex = 0;
  showProtocolFields();
  f.key.type = "password";
  $("#editor-title").textContent = id ? "Edit device" : "New device";
  $("#ed-remove").hidden = !id;
  $("#editor-modal").hidden = false;
  (id ? f.name : f.id).focus();
}

// Show only the fields that belong to the chosen protocol.
function showProtocolFields() {
  const p = $("#editor").protocol.value;
  $$("#editor [data-only]").forEach((el) => (el.hidden = el.dataset.only !== p));
  $("#editor-hint").hidden = !!p;
}

function closeEditor() {
  editingId = null;
  $("#editor-modal").hidden = true;
}

async function saveEditor(ev) {
  ev.preventDefault();
  const f = $("#editor");
  if (!f.protocol.value) { toast("Choose the device's protocol first", true); return; }
  const device = {
    protocol: f.protocol.value, name: f.name.value, id: f.id.value, key: f.key.value, ip: f.ip.value,
    version: f.version.value, switch_dp: f.switch_dp.value,
  };
  try {
    cfg = await invoke("save_device", { device, originalId: editingId || null });
    if (editingId && editingId !== device.id.trim()) delete status[editingId];
    delete status[device.id.trim()];
    closeEditor();
    renderAll();
    toast("Device saved");
    if (device.ip.trim() && (device.protocol !== "tuya" || device.key.trim())) refreshOne(device.id.trim());
  } catch (e) {
    toast(errText(e), true);
  }
}

async function removeEditing() {
  const d = cfg.devices.find((x) => x.id === editingId);
  if (!d) return;
  if (!(await confirmBox("Remove device?", `"${label(d)}" will be removed from this app. The device itself is not changed.`, "Remove"))) return;
  cfg = await invoke("remove_device", { id: d.id });
  delete status[d.id];
  closeEditor();
  if (!cfg.devices.length) setEditMode(false);
  renderAll();
}

async function scanNetwork() {
  if (scanning) {
    toast("A network scan is already running");
    return;
  }
  await withSpinner($("#btn-scan"), async () => {
    toast("Scanning your network… this takes about 10 seconds");
    scanning = true;
    try {
      const r = await invoke("scan_network");
      cfg = r.config;
      const box = $("#scan-results");
      box.hidden = false;
      box.innerHTML = r.found.length
        ? r.found.map((f) => `
            <div class="r">
              <span class="ip">${esc(f.ip)}</span>
              <span class="who">${f.id ? `<b>${esc(f.name || f.id)}</b>` : "Unknown Tuya device"}${f.version && f.version !== "auto" ? ` · v${esc(f.version)}` : ""}</span>
              ${f.id ? "" : `<button class="btn outline" data-add-ip="${esc(f.ip)}">Add</button>`}
            </div>`).join("")
        : `<div class="r"><span class="who">No Tuya devices answered. Make sure this device is on the same Wi-Fi as your smart devices.</span></div>`;
      toast(r.updated ? `Found ${r.found.length} device(s), updated ${r.updated}` : `Found ${r.found.length} device(s)`);
      scanning = false;
      lastScan = Date.now();
      renderAll();
      refreshAll();
    } catch (e) {
      toast(errText(e), true);
    } finally {
      scanning = false;
      lastScan = Date.now();
    }
  });
}

async function importCloud() {
  const f = $("#cloud-form");
  const args = {
    region: f.region.value,
    accessId: f.access_id.value.trim(),
    accessSecret: f.access_secret.value.trim(),
    deviceId: f.device_id.value.trim(),
  };
  if (!args.accessId || !args.accessSecret || !args.deviceId) {
    toast("Fill in Access ID, Access Secret and a device ID first", true);
    return;
  }
  await withSpinner($("#btn-import"), async () => {
    try {
      const r = await invoke("cloud_import", args);
      cfg = r.config;
      f.access_secret.value = "";
      renderAll();
      toast(`Imported: ${r.added} new, ${r.updated} updated. Now finding them on your network…`);
      showPage("home");
      openAddSheet(); // the scan results show up there
      await scanNetwork();
    } catch (e) {
      toast(errText(e), true);
    }
  });
}

/* ================================================================ sharing
   Share code = the device list as text ("SB1:…"), also drawn as a QR code.
   Phones scan the QR code; computers paste the text. Importing adds or
   updates devices by ID and never removes any. */

let shareTimer = null;

async function showShare() {
  let s;
  try { s = await invoke("share_code"); }
  catch (e) { toast(errText(e), true); return; }
  $("#share-count").textContent = s.svg
    ? `${s.count} device${s.count === 1 ? "" : "s"}. On your phone: About → ⚙ Settings → Share & import → Scan share code.`
    : `${s.count} devices is too many for one QR code. Copy the text code and paste it on the other device instead.`;
  $("#share-qr").innerHTML = s.svg.replace(/^<\?xml[^>]*>\s*/, "");
  $("#share-qr").hidden = !s.svg;
  $("#share-text").textContent = s.code;
  $("#share-modal").hidden = false;
  // Don't leave the keys on screen: close after 60 s.
  let left = 60;
  const tick = () => {
    $("#share-timer").textContent = `Hides in ${left} s`;
    if (left-- <= 0) closeShare();
  };
  clearInterval(shareTimer);
  tick();
  shareTimer = setInterval(tick, 1000);
}

function closeShare() {
  clearInterval(shareTimer);
  $("#share-modal").hidden = true;
  $("#share-qr").innerHTML = "";
  $("#share-text").textContent = "";
}

async function importCode(code) {
  code = (code || "").trim();
  if (!code) { toast("Paste a share code first", true); return; }
  let p;
  try { p = await invoke("preview_share", { code }); }
  catch (e) { toast(errText(e), true); return; }
  if (!p.added && !p.updated) { toast("Already up to date: every device in the code is here"); return; }
  const parts = [p.added && `add ${p.added} new device${p.added === 1 ? "" : "s"}`, p.updated && `update ${p.updated}`].filter(Boolean);
  if (!(await confirmBox("Import devices?", `This will ${parts.join(" and ")}. No devices are removed.`, "Import"))) return;
  try {
    const r = await invoke("import_share", { code });
    cfg = r.config;
    $("#share-input").value = "";
    renderAll();
    toast(`Imported: ${r.result.added} new, ${r.result.updated} updated`);
    refreshAll();
  } catch (e) {
    toast(errText(e), true);
  }
}

async function scanShare() {
  try {
    const perm = await invoke("plugin:barcode-scanner|request_permissions");
    if (perm?.camera !== "granted") {
      toast("Camera access is needed to scan. Allow it in Settings → Apps → TheTimeVortex SmartHome → Permissions.", true);
      return;
    }
  } catch (e) {
    toast(errText(e), true);
    return;
  }
  // windowed: the camera runs behind the (now transparent) page, so our own Cancel button stays usable.
  document.documentElement.classList.add("scanning");
  $("#scan-overlay").hidden = false;
  let content = null;
  try {
    const r = await invoke("plugin:barcode-scanner|scan", { windowed: true, formats: ["QR_CODE"] });
    content = r?.content;
  } catch (e) {
    if (!/cancel/i.test(errText(e))) toast(errText(e), true);
  } finally {
    document.documentElement.classList.remove("scanning");
    $("#scan-overlay").hidden = true;
  }
  if (content) await importCode(content);
}

/* ================================================================ settings */

function renderSettings() {
  const s = cfg.settings;
  $("#theme-grid").innerHTML = THEMES.map(([id, name]) => `
    <button class="swatch ${s.theme === id ? "sel" : ""}" data-theme="${id}" data-pick="${id}">
      <span class="b1"></span><span class="b2"></span><span class="lbl">${name}</span>
    </button>`).join("");
  $("#set-refresh").value = String(s.refresh_interval ?? 30);
  $("#set-launch").checked = !!s.refresh_on_launch;
  $("#set-confirm").checked = !!s.confirm_all_off;
  $("#set-details").checked = !!s.show_details;
  $("#set-updates").checked = !!s.check_updates_on_launch;
  $("#set-autoscan").checked = !!s.auto_scan;
  $("#set-scan-interval").value = String(s.auto_scan_interval ?? 60);
  $("#set-scan-interval").disabled = !s.auto_scan;
  $("#set-scanfail").checked = !!s.scan_on_failure;
  // Shown on the collapsed card headers.
  $("#theme-name").textContent = (THEMES.find(([id]) => id === s.theme) || THEMES[0])[1];
  const every = $("#set-scan-interval").selectedOptions[0]?.textContent || "";
  $("#scan-summary").textContent = s.auto_scan ? `Every ${every}` : "Off";
  $("#set-dir").value = info.config_dir || "";
  const f = $("#cloud-form");
  if (s.cloud_region) f.region.value = s.cloud_region;
  if (s.cloud_access_id && !f.access_id.value) f.access_id.value = s.cloud_access_id;
}

async function saveSettings(patch) {
  try {
    cfg = await invoke("save_settings", { settings: { ...cfg.settings, ...patch } });
  } catch (e) {
    toast(errText(e), true);
  }
  applyTheme();
  scheduleRefresh();
  scheduleScan();
  renderAll();
}

function applyTheme() {
  document.documentElement.dataset.theme = cfg.settings.theme || "amethyst";
}

function scheduleRefresh() {
  clearInterval(refreshTimer);
  const secs = Number(cfg.settings.refresh_interval) || 0;
  if (secs > 0) refreshTimer = setInterval(() => { if (!busy.size && !document.hidden) refreshAll(); }, secs * 1000);
}

/* ================================================================ console */

let logCount = -1;
async function renderConsole(force) {
  const lines = await invoke("get_logs");
  if (!force && lines.length === logCount) return;
  logCount = lines.length;
  $("#dbg-log-count").textContent = `${lines.length} line${lines.length === 1 ? "" : "s"}`;
  const box = $("#console");
  const atBottom = box.scrollTop + box.clientHeight >= box.scrollHeight - 20;
  box.innerHTML = lines.length
    ? lines.map((l) => `<div><span class="t">${esc(l.time)}</span> <span class="lv ${l.level}">${l.level}</span>${esc(l.message)}</div>`).join("")
    : `<div class="t">Nothing logged yet.</div>`;
  if (atBottom || force) box.scrollTop = box.scrollHeight;
}

const logText = (lines) => lines.map((l) => `${l.time} ${l.level.padEnd(5)} ${l.message}`).join("\n");

async function copyLog() {
  await copyText(logText(await invoke("get_logs")), "Log copied");
}

/* ================================================================ debug
   A hidden tab, unlocked like Android's developer options: tap the icon on
   About 7 times. The unlock is remembered for this install only. */

const UNLOCK_TAPS = 7;
let taps = 0;
let tapTimer = null;
const debugUnlocked = () => localStorage.getItem("debug-unlocked") === "1";

function applyDebugTab() {
  $("#tab-debug").hidden = !debugUnlocked();
}

function unlockTap() {
  if (debugUnlocked()) { toast("Debug mode is already on"); return; }
  taps++;
  // Taps more than 3 s apart start the count over.
  clearTimeout(tapTimer);
  tapTimer = setTimeout(() => (taps = 0), 3000);
  const left = UNLOCK_TAPS - taps;
  if (left <= 0) {
    taps = 0;
    localStorage.setItem("debug-unlocked", "1");
    applyDebugTab();
    toast("Debug mode is on. The Debug tab is now in the menu.");
  } else if (taps >= 3) {
    toast(`You are ${left} tap${left === 1 ? "" : "s"} away from debug mode`);
  }
}

function hideDebugTab() {
  localStorage.removeItem("debug-unlocked");
  applyDebugTab();
  showPage("about");
  toast("Debug tab hidden. Tap the icon 7 times to bring it back.");
}

// The config as it would be saved, with local keys masked unless asked for.
function configForDebug(showKeys) {
  const c = JSON.parse(JSON.stringify(cfg));
  if (!showKeys) for (const d of c.devices) if (d.key) d.key = "•".repeat(d.key.length);
  return c;
}

function debugApp() {
  return {
    Version: `v${info.version}`,
    Platform: info.platform ? platformName() : "—",
    "Config folder": info.config_dir || "—",
    Devices: String(cfg.devices.length),
    "Last refresh": lastRefresh ? lastRefresh.toLocaleTimeString() : "Never",
    "Last scan": lastScan ? new Date(lastScan).toLocaleTimeString() : "Never",
    "Scan running": scanning ? "Yes" : "No",
    "Requests in flight": String(busy.size),
    "Window size": `${innerWidth} × ${innerHeight}`,
  };
}

function renderDebug() {
  const st = cfg.devices.map((d) => ({ name: label(d), ...(status[d.id] || { id: d.id, note: "not checked yet" }) }));
  // Only replace text that changed, so scrolling and selecting in it survive the 1.5 s updates.
  const setText = (el, text) => { if (el.textContent !== text) el.textContent = text; };
  setText($("#dbg-status"), JSON.stringify(st, null, 2));
  const online = cfg.devices.filter((d) => status[d.id]?.online).length;
  $("#dbg-status-sum").textContent = `${online} of ${cfg.devices.length} online`;
  setText($("#dbg-config"), JSON.stringify(configForDebug($("#dbg-keys").checked), null, 2));
  $("#dbg-app").innerHTML = Object.entries(debugApp())
    .map(([k, v]) => `<div><span>${esc(k)}</span><span>${esc(v)}</span></div>`).join("");
}

// Everything above in one text block, for pasting into a bug report. Keys are always masked.
async function copyDebugReport() {
  const lines = await invoke("get_logs");
  const app = Object.entries(debugApp()).map(([k, v]) => `${k}: ${v}`).join("\n");
  const st = cfg.devices.map((d) => ({ name: label(d), ...(status[d.id] || { id: d.id }) }));
  const report = [
    "## TheTimeVortex SmartHome debug report", app,
    "## Device status", JSON.stringify(st, null, 2),
    "## Config (local keys hidden)", JSON.stringify(configForDebug(false), null, 2),
    "## Log", logText(lines),
  ].join("\n\n");
  await copyText(report, "Debug report copied");
}

/* ================================================================ about */

/* ================================================================ updates
   Like Stream247: "Pre-releases" picks the channel (unchecked = releases only,
   checked = pre-releases only) and the dropdown lists that channel. Any
   version can be installed: update, reinstall or downgrade. */

let updInfo = null;         // last check_updates result
let installing = false;

const PLATFORM_NAMES = { linux: "Linux", windows: "Windows", android: "Android", macos: "macOS" };
const platformName = () => PLATFORM_NAMES[info.platform] || info.platform || "this platform";
const selectedRelease = () => updInfo?.releases.find((r) => r.version === $("#upd-version").value);

async function checkUpdates(quiet) {
  const pill = $("#update-pill");
  const prerelease = !!cfg.settings.update_prerelease;
  const channel = prerelease ? "pre-releases" : "releases";
  try {
    const u = await invoke("check_updates", { prerelease });
    if (prerelease !== !!cfg.settings.update_prerelease) return; // channel switched meanwhile
    updInfo = u;
    pill.classList.remove("ok", "warn", "bad");
    pill.classList.add(u.newer ? "warn" : "ok");
    pill.lastElementChild.textContent = u.newer
      ? `Update available · ${u.newest}`
      : u.ahead ? `Newer than all ${channel} · v${u.current}` : `Up to date · v${u.current}`;
    $("#about-checked").textContent = `Today, ${new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
    renderUpdates(u.newer ? u.newest : null);
    if (u.newer) toast(`TheTimeVortex SmartHome ${u.newest} is available. See About.`);
    else if (!quiet) {
      toast(!u.releases.length ? `No ${channel} published yet`
        : u.ahead ? `You're on a newer version than all ${channel}` : "You're on the latest version");
    }
  } catch (e) {
    if (!quiet) toast(errText(e), true);
  }
}

// `pick`: version to select (e.g. the newest when an update is available).
function renderUpdates(pick) {
  const sel = $("#upd-version");
  const u = updInfo;
  const prev = pick || sel.value;
  if (!u) sel.innerHTML = `<option value="">Press "Check for updates"</option>`;
  else if (!u.releases.length) sel.innerHTML = `<option value="">No ${u.prerelease ? "pre-releases" : "releases"} yet</option>`;
  else {
    sel.innerHTML = u.releases.map((r, i) =>
      `<option value="${esc(r.version)}">${esc(r.version)}${i === 0 ? " · newest" : ""}${r.relation === "same" ? " · installed" : ""}</option>`).join("");
    if (u.releases.some((r) => r.version === prev)) sel.value = prev;
  }
  sel.disabled = installing || !u?.releases.length;
  renderInstallButton();
}

function renderInstallButton() {
  if (installing) return; // the button is showing a spinner
  const r = selectedRelease();
  const b = $("#btn-install");
  b.textContent = !r ? "Install" : r.relation === "same" ? "Reinstall" : r.relation === "older" ? "Downgrade" : "Install update";
  let why = "";
  if (updInfo && !updInfo.can_install) why = updInfo.install_note;
  else if (r && !r.asset_url) why = `${r.version} has no download for ${platformName()}.`;
  b.disabled = !r || !!why;
  $("#upd-note").textContent = why;
  $("#upd-note").hidden = !why;
}

function showProgress(done, total) {
  $("#upd-progress").hidden = false;
  const mb = (n) => (n / 1048576).toFixed(1);
  $("#upd-bar").style.width = total ? `${Math.min(100, (done * 100) / total)}%` : "0";
  $("#upd-progress-text").textContent =
    total && done >= total ? (info.platform === "android" ? "Opening the installer…" : "Installing and restarting…")
    : total ? `Downloading… ${mb(done)} of ${mb(total)} MB`
    : done ? `Downloading… ${mb(done)} MB` : "Starting download…";
}

async function installSelected() {
  const r = selectedRelease();
  if (!r || installing) return;
  const verb = r.relation === "same" ? "Reinstall" : r.relation === "older" ? "Downgrade to" : "Install";
  const after = info.platform === "android"
    ? "Android will ask you to confirm the install."
    : "The app restarts when it's done.";
  if (!(await confirmBox(`${verb} ${r.version}?`, `Downloads ${r.asset_name} from GitHub. ${after}`, verb.split(" ")[0]))) return;

  installing = true;
  const btn = $("#btn-install");
  btn.disabled = true;
  btn.innerHTML = `<span class="spin"></span>Installing`;
  $("#upd-version").disabled = true;
  $("#upd-pre").disabled = true;
  showProgress(0, 0);
  try {
    // Desktop: the app restarts and this never returns. Android: returns
    // once the system installer is open.
    toast(await invoke("install_update", { version: r.version, prerelease: updInfo.prerelease }));
  } catch (e) {
    toast(errText(e), true);
  } finally {
    installing = false;
    $("#upd-pre").disabled = false;
    $("#upd-progress").hidden = true;
    renderUpdates();
  }
}

function renderAbout() {
  $("#ver").textContent = `v${info.version}`;
  const pill = $("#update-pill");
  if (!pill.classList.contains("ok") && !pill.classList.contains("warn")) pill.lastElementChild.textContent = `v${info.version}`;
  $("#about-platform").textContent = info.platform ? platformName() : "—";
  $("#upd-pre").checked = !!cfg.settings.update_prerelease;
  $("#btn-scan-share").hidden = !isMobile();
}

/* ================================================================ wiring */

function renderAll() {
  renderHome();
  renderSettings();
  renderAbout();
}

async function reloadConfig() {
  cfg = await invoke("get_config");
}

function wire() {
  $("#tabs").addEventListener("click", (e) => {
    const b = e.target.closest("[data-page]");
    if (b) showPage(b.dataset.page);
  });
  document.addEventListener("click", (e) => {
    const go = e.target.closest("[data-goto]");
    if (go) showPage(go.dataset.goto);
    const link = e.target.closest("[data-url]");
    if (link) { e.preventDefault(); openUrl(link.dataset.url); }
  });

  // Home: normal mode switches devices; edit mode reorders or opens the editor.
  $("#plug-grid").addEventListener("click", async (e) => {
    if (editMode) {
      const mv = e.target.closest("[data-move]");
      if (mv) {
        if (mv.disabled) return;
        cfg = await invoke("move_device", { id: mv.dataset.id, delta: Number(mv.dataset.move) });
        renderAll();
        return;
      }
      const tile = e.target.closest("[data-tile]");
      if (tile) openEditor(tile.dataset.tile);
      return;
    }
    const b = e.target.closest(".power");
    if (!b || b.disabled) return;
    const id = b.dataset.id;
    setPower(id, !(status[id]?.on === true));
  });
  $("#btn-edit").onclick = () => setEditMode(!editMode);
  $("#btn-refresh").onclick = (e) => withSpinner(e.currentTarget, refreshAll);
  $("#btn-add-sheet").onclick = openAddSheet;
  $("#btn-empty-add").onclick = openAddSheet;
  $("#btn-all-on").onclick = () => setAll(true);
  $("#btn-all-off").onclick = () => setAll(false);

  // Add devices sheet and editor
  $("#add-close").onclick = closeAddSheet;
  $("#add-modal").addEventListener("click", (e) => { if (e.target.id === "add-modal" && !scanning) closeAddSheet(); });
  $("#btn-add").onclick = () => openEditor("");
  $("#ed-cancel").onclick = closeEditor;
  $("#editor").protocol.onchange = showProtocolFields;
  $("#ed-remove").onclick = removeEditing;
  $("#editor").addEventListener("submit", saveEditor);
  $("#key-eye").onclick = () => {
    const k = $("#editor").key;
    k.type = k.type === "password" ? "text" : "password";
  };
  $("#btn-scan").onclick = scanNetwork;
  $("#btn-share").onclick = showShare;
  $("#share-close").onclick = closeShare;
  $("#share-copy").onclick = () => copyText($("#share-text").textContent, "Share code copied");
  $("#btn-scan-share").onclick = scanShare;
  $("#scan-cancel").onclick = () => invoke("plugin:barcode-scanner|cancel").catch(() => {});
  $("#btn-paste-import").onclick = () => importCode($("#share-input").value);
  $("#share-input").addEventListener("keydown", (e) => { if (e.key === "Enter") importCode(e.target.value); });
  $("#btn-import").onclick = importCloud;
  $("#scan-results").addEventListener("click", (e) => {
    const b = e.target.closest("[data-add-ip]");
    if (!b) return;
    openEditor("");
    const f = $("#editor");
    f.ip.value = b.dataset.addIp;
    f.protocol.value = "tuya"; // the scan only finds Tuya devices so far
    showProtocolFields();
  });

  // Settings: remember which collapsible cards are open (this install only).
  const openCards = JSON.parse(localStorage.getItem("settings-open") || "null");
  $$("#page-settings details.card").forEach((d) => {
    if (openCards) d.open = openCards.includes(d.dataset.card);
    d.addEventListener("toggle", () => {
      const open = $$("#page-settings details.card").filter((x) => x.open).map((x) => x.dataset.card);
      localStorage.setItem("settings-open", JSON.stringify(open));
    });
  });
  $("#theme-grid").addEventListener("click", (e) => {
    const s = e.target.closest("[data-pick]");
    if (s) saveSettings({ theme: s.dataset.pick });
  });
  $("#set-refresh").onchange = (e) => saveSettings({ refresh_interval: Number(e.target.value) });
  $("#set-launch").onchange = (e) => saveSettings({ refresh_on_launch: e.target.checked });
  $("#set-confirm").onchange = (e) => saveSettings({ confirm_all_off: e.target.checked });
  $("#set-details").onchange = (e) => saveSettings({ show_details: e.target.checked });
  $("#set-updates").onchange = (e) => saveSettings({ check_updates_on_launch: e.target.checked });
  $("#set-autoscan").onchange = (e) => saveSettings({ auto_scan: e.target.checked });
  $("#set-scan-interval").onchange = (e) => saveSettings({ auto_scan_interval: Number(e.target.value) });
  $("#set-scanfail").onchange = (e) => saveSettings({ scan_on_failure: e.target.checked });

  // Debug
  $("#about-icon").addEventListener("click", unlockTap);
  $("#btn-clear-log").onclick = async () => { await invoke("clear_logs"); renderConsole(true); };
  $("#btn-copy-log").onclick = copyLog;
  $("#dbg-keys").onchange = renderDebug;
  $("#btn-dbg-refresh").onclick = (e) => withSpinner(e.currentTarget, refreshAll);
  $("#btn-dbg-scan").onclick = (e) => {
    if (scanning) { toast("A network scan is already running"); return; }
    withSpinner(e.currentTarget, async () => {
      const r = await backgroundScan();
      if (r) toast(`Scan found ${r.found.length} device(s), updated ${r.updated}. Details are in the console.`);
    });
  };
  $("#btn-dbg-hide").onclick = hideDebugTab;
  $("#btn-dbg-report").onclick = copyDebugReport;

  // About
  $("#btn-github").onclick = () => openUrl(`https://github.com/${info.repo}`);
  $("#btn-releases").onclick = () => openUrl(selectedRelease()?.url || updInfo?.releases_url || `https://github.com/${info.repo}/releases`);
  $("#btn-updates").onclick = (e) => withSpinner(e.currentTarget, () => checkUpdates(false));
  $("#btn-install").onclick = installSelected;
  $("#upd-version").onchange = renderInstallButton;
  $("#upd-pre").onchange = async (e) => {
    await saveSettings({ update_prerelease: e.target.checked });
    updInfo = null; // the list belongs to the other channel now
    renderUpdates();
    await withSpinner($("#btn-updates"), () => checkUpdates(false));
  };
  if (TAURI?.event) TAURI.event.listen("update-progress", (e) => { if (installing) showProgress(e.payload.done, e.payload.total); });

  // Keep "Last refresh" ticking; refresh when the app comes back to the foreground.
  setInterval(() => ($("#st-refresh").textContent = ago(lastRefresh)), 15000);
  document.addEventListener("visibilitychange", () => {
    const secs = Number(cfg.settings.refresh_interval) || 0;
    if (!document.hidden && secs && lastRefresh && Date.now() - lastRefresh > secs * 1000) refreshAll();
    // Timers don't run while the app is in the background (Android), so catch up on a missed scan.
    const mins = Number(cfg.settings.auto_scan_interval) || 0;
    if (!document.hidden && cfg.settings.auto_scan && mins && Date.now() - Math.max(lastScan, launchedAt) > mins * 60 * 1000) autoScan();
  });
}

async function init() {
  wire();
  applyDebugTab();
  try {
    [cfg, info] = await Promise.all([invoke("get_config"), invoke("app_info")]);
  } catch (e) {
    toast(`Couldn't load settings: ${errText(e)}`, true);
  }
  applyTheme();
  renderAll();
  scheduleRefresh();
  scheduleScan();
  renderUpdates();
  if (cfg.settings.refresh_on_launch) refreshAll();
  if (cfg.settings.check_updates_on_launch) checkUpdates(true);
}

init();

/* ================================================================ demo backend
   Used only when the page is opened outside Tauri (e.g. in a normal browser),
   so the design can be previewed without building the app. */

function demoInvoke(cmd, args = {}) {
  const D = (demoInvoke.state ??= {
    cfg: {
      devices: [
        { id: "eb1a2b3c4d5e6f7a8b9c0d", name: "Desk Lamp", protocol: "tuya", key: "abcdefghijklmnop", ip: "10.0.0.57", version: "3.3", switch_dp: "" },
        { id: "eb9f8e7d6c5b4a3f2e1d0c", name: "Space Heater", protocol: "tuya", key: "abcdefghijklmnop", ip: "10.0.0.59", version: "3.4", switch_dp: "" },
        { id: "ebffeeddccbbaa99887766", name: "Fish Tank", protocol: "", key: "", ip: "", version: "auto", switch_dp: "" },
      ],
      settings: { theme: "amethyst", refresh_interval: 30, refresh_on_launch: true, confirm_all_off: true, show_details: true, check_updates_on_launch: false, update_prerelease: false, auto_scan: false, auto_scan_interval: 60, scan_on_failure: true, cloud_region: "us", cloud_access_id: "" },
    },
    on: { eb1a2b3c4d5e6f7a8b9c0d: true, eb9f8e7d6c5b4a3f2e1d0c: false },
    logs: [
      { time: "12:04:28", level: "INFO", message: "TheTimeVortex SmartHome v0.1.0 started (demo mode)" },
      { time: "12:04:29", level: "INFO", message: "Loaded 3 device(s)" },
      { time: "12:04:31", level: "WARN", message: "Fish Tank: No IP address yet. Use ＋ → Scan network on Home." },
    ],
  });
  const clone = (x) => JSON.parse(JSON.stringify(x));
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const st = (id) => {
    const d = D.cfg.devices.find((x) => x.id === id);
    if (d && !d.protocol) return { id, online: false, error: "Choose this device's protocol: ✎ on Home, then tap the device." };
    if (!d || !d.ip || !d.key) return { id, online: false, error: "No IP address yet. Use ＋ → Scan network on Home." };
    const on = !!D.on[id];
    return { id, online: true, on, switch_dp: "1", version: d.version === "auto" ? "3.3" : d.version, power: id.startsWith("eb9") && on ? 1480.5 : null };
  };
  switch (cmd) {
    case "get_config": return Promise.resolve(clone(D.cfg));
    case "app_info": return Promise.resolve({ version: "0.1.0", repo: "TheDoctorTTV/thetimevortex-smarthome", config_dir: "~/.config/com.thetimevortex.smarthome", platform: "linux" });
    case "save_settings": D.cfg.settings = args.settings; return Promise.resolve(clone(D.cfg));
    case "device_status": return wait(500).then(() => st(args.id));
    case "set_power": D.on[args.id] = args.on; return wait(400).then(() => st(args.id));
    case "get_logs": return Promise.resolve(clone(D.logs));
    case "clear_logs": D.logs = []; return Promise.resolve();
    case "check_updates": {
      const rel = (version, relation, pre) => ({ version, name: version, date: "", url: "", relation, asset_name: `TheTimeVortex-SmartHome-${version}-x86_64.AppImage`, asset_url: "https://example.invalid/demo" });
      const releases = args.prerelease
        ? [rel("0.2.0-alpha1", "newer"), rel("0.1.0-alpha1", "older")]
        : [rel("0.1.0", "same")];
      return wait(500).then(() => ({ current: "0.1.0", prerelease: args.prerelease, releases, newest: releases[0].version,
        newer: releases[0].relation === "newer", ahead: false, can_install: true, install_note: "", releases_url: "" }));
    }
    case "install_update": return wait(1200).then(() => Promise.reject("Demo mode: installing needs the real app"));
    case "save_device": {
      const i = D.cfg.devices.findIndex((x) => x.id === (args.originalId ?? args.device.id));
      if (i >= 0) D.cfg.devices[i] = args.device; else D.cfg.devices.push(args.device);
      return Promise.resolve(clone(D.cfg));
    }
    case "remove_device": D.cfg.devices = D.cfg.devices.filter((x) => x.id !== args.id); return Promise.resolve(clone(D.cfg));
    case "move_device": {
      const a = D.cfg.devices, i = a.findIndex((x) => x.id === args.id), j = Math.max(0, Math.min(a.length - 1, i + args.delta));
      a.splice(j, 0, a.splice(i, 1)[0]);
      return Promise.resolve(clone(D.cfg));
    }
    case "scan_network": return wait(1500).then(() => ({ found: [{ ip: "10.0.0.57", id: "eb1a2b3c4d5e6f7a8b9c0d", name: "Desk Lamp", version: "3.3" }, { ip: "10.0.0.59", id: "eb9f8e7d6c5b4a3f2e1d0c", name: "Space Heater", version: "3.4" }, { ip: "10.0.0.61", id: null, name: null, version: null }], updated: 0, config: clone(D.cfg) }));
    case "cloud_import": return wait(800).then(() => Promise.reject("Demo mode: cloud import needs the real app"));
    case "share_code": {
      const code = "SB1:" + btoa(JSON.stringify({ devices: D.cfg.devices })).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
      // Placeholder pattern instead of a real QR code (the real app draws it in Rust).
      let rects = "";
      for (let y = 0; y < 25; y++) for (let x = 0; x < 25; x++) if ((x * 7 + y * 13 + x * y) % 3 === 0) rects += `<rect x="${x + 2}" y="${y + 2}" width="1" height="1"/>`;
      return Promise.resolve({ code, count: D.cfg.devices.length, svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29"><rect width="29" height="29" fill="#fff"/>${rects}</svg>` });
    }
    case "preview_share":
    case "import_share": {
      let incoming;
      try { incoming = JSON.parse(atob(args.code.trim().replace(/^SB1:/, "").replace(/-/g, "+").replace(/_/g, "/"))).devices; }
      catch { return Promise.reject("The share code is damaged or incomplete. Copy it again."); }
      const devs = cmd === "import_share" ? D.cfg.devices : clone(D.cfg.devices);
      const r = { added: 0, updated: 0, unchanged: 0 };
      for (const n of incoming) {
        const o = devs.find((d) => d.id === n.id);
        if (!o) { devs.push(n); r.added++; continue; }
        const before = JSON.stringify(o);
        for (const k of ["name", "protocol", "key", "ip", "switch_dp"]) if (n[k]) o[k] = n[k];
        if (n.version && n.version !== "auto") o.version = n.version;
        JSON.stringify(o) === before ? r.unchanged++ : r.updated++;
      }
      return Promise.resolve(cmd === "import_share" ? { config: clone(D.cfg), result: r } : r);
    }
    default: return Promise.reject(`Unknown command ${cmd}`);
  }
}
