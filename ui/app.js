"use strict";

/* ================================================================ backend */

const TAURI = window.__TAURI__;
const invoke = TAURI ? TAURI.core.invoke : demoInvoke;
// Writes a line to the app's log (Debug → Console). Never awaited, never throws.
const log = (level, message) => { invoke("log_ui", { level, message }).catch(() => {}); };

// The backend logs the attempt and any failure (see open_link in lib.rs).
function openUrl(url) {
  if (!TAURI) return window.open(url, "_blank");
  invoke("open_link", { url }).catch((e) => toast(`Couldn't open the link: ${errText(e)}`, true));
}

// Anything that slips through: shown nowhere else, so at least log it.
window.addEventListener("error", (e) => log("ERROR", `${e.message} (${(e.filename || "").split("/").pop()}:${e.lineno})`));
window.addEventListener("unhandledrejection", (e) => log("ERROR", `Unhandled: ${errText(e.reason)}`));

const THEMES = [
  ["amethyst", "Amethyst"], ["cobalt", "Cobalt"], ["ruby", "Ruby"], ["graphite", "Graphite"],
  ["evergreen", "Evergreen"], ["lagoon", "Lagoon"], ["amber", "Amber"], ["rose", "Rose"],
  ["ember", "Ember"], ["midnight", "Midnight"],
];

// Local protocols this version can talk, as [value, label]. Must match
// PROTOCOLS in src-tauri/src/config.rs. A device's protocol is never guessed
// by the UI: a new device starts with none and the user picks one.
const PROTOCOLS = [["tuya", "Tuya (Smart Life)"], ["kasa", "Kasa (TP-Link)"]];
const protoName = (p) => PROTOCOLS.find(([v]) => v === p)?.[1].replace(/ \(.*\)$/, "") || p;

/* Icons: Tabler Icons (outline), MIT license, (c) 2020-2026 Paweł Kuna,
   https://github.com/tabler/tabler-icons. Each is pasted as its inner paths
   (24×24, stroke-based); size and stroke come from style.css. */
const POWER_SVG =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 6a7.75 7.75 0 1 0 10 0"/><path d="M12 4l0 8"/></svg>';
// Outlet (Tabler "outlet"), shown in the round badge on each plug tile.
const OUTLET_SVG =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6a2 2 0 0 1 2 -2h12a2 2 0 0 1 2 2v12a2 2 0 0 1 -2 2h-12a2 2 0 0 1 -2 -2l0 -12"/><path d="M8.5 12a.5 .5 0 1 0 1 0a.5 .5 0 1 0 -1 0" fill="currentColor"/><path d="M14.5 12a.5 .5 0 1 0 1 0a.5 .5 0 1 0 -1 0" fill="currentColor"/></svg>';
// Two overlapping squares, for group tiles.
const GROUP_SVG =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 5a2 2 0 0 1 2 -2h10a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2l0 -10"/><path d="M17 17v2a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-10a2 2 0 0 1 2 -2h2"/></svg>';
// Grip (☰-style dots), the drag handle on tiles in edit mode.
const GRIP_SVG =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"/><path d="M8 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"/><path d="M8 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"/><path d="M14 5a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"/><path d="M14 12a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"/><path d="M14 19a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"/></svg>';
const gripButton = (label) =>
  `<button type="button" class="drag-handle" title="Drag to reorder (or use the arrow keys)" aria-label="Move ${esc(label)}">${GRIP_SVG}</button>`;
const MINUS_SVG = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12l14 0"/></svg>';
const PLUS_SVG = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5l0 14"/><path d="M5 12l14 0"/></svg>';
// A tile's corner in edit mode: the grip, and on a room's tab a − before it
// that takes the tile out of the room (the device or group itself stays).
const editCorner = (id, name) => (openRoom()
  ? `<div class="edit-corner"><button type="button" class="tile-minus" data-unroom="${esc(id)}"
      title="Take out of this room" aria-label="Take ${esc(name)} out of this room">${MINUS_SVG}</button>${gripButton(name)}</div>`
  : gripButton(name));
// Light bulb, for devices that report themselves as a bulb or light strip.
const BULB_SVG =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 12h1m8 -9v1m8 8h1m-15.4 -6.4l.7 .7m12.1 -.7l-.7 .7"/><path d="M9 16a5 5 0 1 1 6 0a3.5 3.5 0 0 0 -1 3a2 2 0 0 1 -4 0a3.5 3.5 0 0 0 -1 -3"/><path d="M9.7 17l4.6 0"/></svg>';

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
  log(bad ? "WARN" : "DEBUG", `Toast: ${msg}`);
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
    // Every confirm box logs the choice. Only the title: the text can name devices.
    const done = (v) => { $("#modal").hidden = true; log("INFO", `Confirm "${title}": ${v ? yes : "Cancel"}`); resolve(v); };
    $("#modal-yes").onclick = () => done(true);
    $("#modal-no").onclick = () => done(false);
  });
}

/* Round icon buttons (↻): the icon itself spins while fn runs, and when
   it's done it finishes the turn it's on instead of stopping mid-way. */
async function spinWhile(btn, fn) {
  if (btn.classList.contains("spinning")) return;
  btn.classList.add("spinning");
  try { return await fn(); }
  finally {
    const svg = btn.querySelector("svg");
    const stop = () => btn.classList.remove("spinning");
    if (reduceMotion() || !svg?.getAnimations().length) stop();
    else svg.addEventListener("animationiteration", stop, { once: true });
  }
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

/* ================================================================ navigation */

// Pages without a tab of their own, and the tab that stays highlighted for them.
const PARENT_TAB = { settings: "about" };

// `from`: the button that opened the page, if it should expand out of it
// (⚙ → Settings, ← → About). Tabs leave it out and get the plain fade.
function showPage(name, from) {
  endPageExpand();
  const prev = $(".page.active");
  const page = $(`#page-${name}`);
  const expand = from && prev && prev !== page && !reduceMotion();
  // Measure the button before the pages switch: once its page is hidden it
  // has no box (0×0 at the window's top-left corner).
  const btn = expand && { r: from.getBoundingClientRect(), bg: getComputedStyle(from).backgroundColor };
  const tab = PARENT_TAB[name] || name;
  $$(".tabs .nav-item").forEach((b) => b.classList.toggle("active", b.dataset.page === tab));
  moveNavIndicator();
  if (name !== "home") setEditMode(false);
  if (prev !== page) log("DEBUG", `Page: ${name}`);
  $$(".page").forEach((p) => {
    p.classList.toggle("active", p === page);
    // Hidden now, so dropping .no-fade can't replay its fade-in.
    if (p !== page) p.classList.remove("no-fade");
  });
  clearInterval(consoleTimer);
  if (name === "debug") {
    renderConsole(true);
    renderDebug();
    consoleTimer = setInterval(() => { renderConsole(false); renderDebug(); }, 1500);
  }
  if (expand) expandPage(page, prev, btn); // scrolls to the top when it swaps
  else window.scrollTo({ top: 0 });
}

/* The button's own color grows out of it as a circle until it fills the
   window; then the pages swap underneath it and it fades away.

     grow (old page still shown) ──▶ swap pages ──▶ fade the circle out

   The circle is one plain div (.page-expand) animated with transform and
   opacity only. The compositor does those, so the page itself is never
   redrawn while it runs. (The old version animated clip-path on the whole
   page, which redraws every frame: choppy on a big desktop window.)
   The new page skips its usual fade-in (.no-fade): it's covered when it
   appears, and replaying that fade after the circle had gone was the blink
   at the end. z-index 5 keeps the circle under the mobile tab bar. */
let pageExpand = null; // { cleanup } while an expand is running

// btn: { r: the button's box (viewport px), bg: its background color }.
function expandPage(page, prev, btn) {
  const { r } = btn;
  const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
  // Radius that reaches the window's farthest corner.
  const R = Math.hypot(Math.max(cx, innerWidth - cx), Math.max(cy, innerHeight - cy));

  prev.classList.add("leaving"); // old page stays shown while the circle grows
  page.classList.add("waiting", "no-fade");

  const dot = document.createElement("div");
  dot.className = "page-expand";
  Object.assign(dot.style, {
    left: `${cx - R}px`, top: `${cy - R}px`, width: `${2 * R}px`, height: `${2 * R}px`,
    background: btn.bg,
  });
  document.body.append(dot);

  let swapped = false;
  const swap = () => {
    if (swapped) return;
    swapped = true;
    prev.classList.remove("leaving");
    page.classList.remove("waiting");
    window.scrollTo({ top: 0 });
  };
  let fade = null;
  const grow = dot.animate(
    [{ transform: `scale(${r.width / (2 * R)})` }, { transform: "scale(1)" }],
    { duration: 380, easing: "cubic-bezier(.4,0,.2,1)", fill: "forwards" },
  );
  const cleanup = () => {
    grow.cancel();
    fade?.cancel();
    swap();
    dot.remove();
    pageExpand = null;
  };
  grow.onfinish = () => {
    swap();
    fade = dot.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 320, easing: "ease-out", fill: "forwards" });
    fade.onfinish = cleanup;
  };
  pageExpand = { cleanup };
}

// Ends a running expand at once (another page was picked mid-animation).
function endPageExpand() { pageExpand?.cleanup(); }

const reduceMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

// What the nav pill covers: the whole active tab on desktop, only its icon
// on mobile (where the bar is a bottom tab bar). null if no tab is showing.
function navTarget() {
  const item = $(".tabs .nav-item.active");
  if (!item || item.hidden) return null;
  return matchMedia("(max-width: 720px)").matches ? item.querySelector(".ni-icon") : item;
}

// el's box in px, relative to the .tabs box (the pill's containing block).
function relRect(el, box) {
  const r = el.getBoundingClientRect(), b = box.getBoundingClientRect();
  return { x: r.left - b.left, y: r.top - b.top, w: r.width, h: r.height };
}

/* Moves an indicator (the sidebar's accent pill, the open room tab) to
   cover `target`, both inside `box`. With animate, it doesn't just slide:
   the edge facing the new spot runs ahead and the back edge lags, so it
   stretches toward it and thins a little (keyframe at 42 %), then catches
   up and settles with a slight overshoot. Starting from its current box
   means a tap mid-animation carries on smoothly. `thin: false` keeps the
   height (the room tab must stay on the banner's edge). Returns true if it
   animated. Scroll offsets count, for a box that scrolls sideways. */
function slideIndicator(ind, box, target, animate = true, thin = true) {
  const at = (el) => {
    const r = relRect(el, box);
    return { x: r.x + box.scrollLeft, y: r.y + box.scrollTop, w: r.w, h: r.h };
  };
  const from = at(ind); // read before cancelling: includes any running animation
  const to = at(target);
  const css = (r) => ({ left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
  ind.getAnimations().forEach((a) => a.cancel());
  Object.assign(ind.style, css(to));

  const moved = Math.abs(to.x - from.x) + Math.abs(to.y - from.y) > 1;
  if (!animate || !moved || !ind.classList.contains("ready") || reduceMotion()) {
    ind.classList.add("ready");
    return false;
  }

  // One axis at a time: start/end edges halfway through the move.
  const lerp = (a, b, t) => a + (b - a) * t;
  const stretch = (s0, len0, s1, len1) => {
    const e0 = s0 + len0, e1 = s1 + len1;
    const fwd = s1 > s0;
    const s = lerp(s0, s1, fwd ? 0.3 : 0.85);
    const e = lerp(e0, e1, fwd ? 0.85 : 0.3);
    return [s, e - s];
  };
  let [mx, mw] = stretch(from.x, from.w, to.x, to.w);
  let [my, mh] = stretch(from.y, from.h, to.y, to.h);
  // Thin it across the direction of travel, keeping it centered.
  if (!thin) { /* keep its height */ }
  else if (Math.abs(to.x - from.x) >= Math.abs(to.y - from.y)) { my += mh * 0.07; mh *= 0.86; }
  else { mx += mw * 0.03; mw *= 0.94; }

  ind.animate([
    { ...css(from), easing: "cubic-bezier(.4,0,.2,1)" },
    { ...css({ x: mx, y: my, w: mw, h: mh }), offset: 0.42, easing: "cubic-bezier(.3,1.35,.55,1)" },
    css(to),
  ], { duration: 480 });
  return true;
}

// The sidebar's accent pill (#nav-ind), behind the active tab.
function moveNavIndicator(animate = true) {
  const ind = $("#nav-ind"), tabs = $("#tabs");
  const target = navTarget();
  if (!target) { ind.classList.remove("ready"); return; }
  if (!slideIndicator(ind, tabs, target, animate)) return;

  // Restart the icon bounce on the tab the pill is heading to.
  const item = $(".tabs .nav-item.active");
  item.classList.remove("pop");
  void item.offsetWidth;
  item.classList.add("pop");
  item.addEventListener("animationend", () => item.classList.remove("pop"), { once: true });
}

/* Makes a <details> open and close with an animation. A <details> on its own
   shows or hides its content instantly, and CSS can't animate to
   height: auto in every webview we ship (WebKitGTK on Linux), so the
   summary click is taken over here:
   - opening: set `open` first (so the content exists), then animate the
     element's height from the closed height up to its full height.
   - closing: animate down to the summary's height and only clear `open`
     at the end; clearing it first would make the content vanish at once.
     `.closing` flips the arrow back straight away.
   The content fades and slides a little as well. A click mid-animation
   reverses from the current height. With reduced motion turned on, the
   browser's normal instant toggle is left alone. */
function animateDetails(d) {
  const sum = d.querySelector(":scope > summary");
  if (!sum) return;
  sum.addEventListener("click", (e) => {
    if (reduceMotion()) return;
    e.preventDefault();
    const opening = !d.open || d.classList.contains("closing");
    const start = d.offsetHeight; // includes a running animation
    d._anims?.forEach((a) => a.cancel());
    d.classList.toggle("closing", !opening);
    d.open = true;

    const cs = getComputedStyle(d);
    const edges = ["paddingTop", "paddingBottom", "borderTopWidth", "borderBottomWidth"]
      .reduce((n, k) => n + parseFloat(cs[k]), 0);
    const end = opening ? d.offsetHeight : sum.offsetHeight + edges;
    // Longer for taller content, within 240–460 ms.
    const duration = Math.min(460, 240 + Math.abs(end - start) * 0.4);
    const easing = "cubic-bezier(.2,.8,.2,1)";

    d.style.overflow = "hidden";
    const grow = d.animate([{ height: `${start}px` }, { height: `${end}px` }], { duration, easing });
    const content = [...d.children].filter((c) => c !== sum);
    const fades = content.map((c) => c.animate(
      opening
        ? [{ opacity: 0, transform: "translateY(-6px)" }, { opacity: 1, transform: "none" }]
        : [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "translateY(-6px)" }],
      { duration: opening ? duration : duration * 0.6, easing, fill: "forwards" },
    ));
    d._anims = [grow, ...fades];
    grow.onfinish = () => {
      d._anims.forEach((a) => a.cancel());
      d._anims = null;
      d.style.overflow = "";
      if (!opening) { d.open = false; d.classList.remove("closing"); }
    };
  });
}

/* ================================================================ morph
   A pop-up that grows out of the thing that opened it (a light's tile, a
   button) and shrinks back into it when closed.

   Scaling the card itself would stretch its text and squash its corners,
   so a plain "ghost" box does the moving instead: a contentless div that
   animates left/top/width/height, corner radius and color from the source's
   box to the card's box. The real card stays where it belongs and only
   fades in once the ghost has nearly arrived (out first when closing). The
   backdrop fades too.

   The source is passed as a CSS selector, not an element, because Home
   redraws its tiles (innerHTML) whenever a status changes, so a stored
   element could already be gone when the panel closes. The source is
   hidden while its pop-up is open, so it looks lifted out of the page. That's
   a <style> rule, so it survives those redraws as well. */

const MORPH_OPEN_MS = 440;
const MORPH_CLOSE_MS = 360;
const MORPH_EASE = "cubic-bezier(.2,.9,.25,1)";

function setMorphHidden(sel) {
  let st = $("#morph-hide");
  if (!st) {
    st = document.createElement("style");
    st.id = "morph-hide";
    document.head.append(st);
  }
  st.textContent = sel ? `${sel} { visibility: hidden !important; }` : "";
}

// The source's box and look, or null if it's gone or off screen (then the
// pop-up just fades and scales in place).
function morphSource(sel) {
  const el = sel && $(sel);
  if (!el) return null;
  const r = el.getBoundingClientRect();
  if (!r.width || r.bottom < 0 || r.top > innerHeight) return null;
  const cs = getComputedStyle(el);
  const clear = cs.backgroundColor === "rgba(0, 0, 0, 0)" || cs.backgroundColor === "transparent";
  // Pill buttons use a 999px radius. Clamp it to half the height, which
  // looks the same, so the corners round off smoothly into the card's
  // instead of staying a pill until the last few frames.
  const radius = `${Math.min(parseFloat(cs.borderRadius) || 0, r.height / 2, r.width / 2)}px`;
  return { r, bg: clear ? null : cs.backgroundColor, radius };
}

const ghostBox = (r) => ({ left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` });

// Stops a morph that's still running (a quick open-close-open) without
// running its end step.
function stopMorph(modal) {
  const m = modal._morph;
  if (!m) return null;
  m.anims.forEach((a) => a.cancel());
  m.ghost?.remove();
  modal._morph = null;
  return m.sel;
}

function morphOpen(modal, sel) {
  stopMorph(modal);
  modal._morphSel = sel; // for morphClose, after this morph has finished
  modal.hidden = false;
  if (reduceMotion()) return;
  const card = modal.querySelector(".modal-card");
  const ccs = getComputedStyle(card);
  const src = morphSource(sel);
  const anims = [modal.animate(
    [{ backgroundColor: "rgba(0,0,0,0)" }, { backgroundColor: getComputedStyle(modal).backgroundColor }],
    { duration: MORPH_OPEN_MS, easing: "ease-out" },
  )];
  modal._morph = { anims, ghost: null, sel };
  if (!src) {
    anims.push(card.animate([{ opacity: 0, transform: "scale(.96)" }, { opacity: 1, transform: "none" }],
      { duration: 260, easing: MORPH_EASE }));
    return;
  }
  setMorphHidden(sel);
  const ghost = document.createElement("div");
  ghost.className = "morph-ghost";
  modal.prepend(ghost);
  modal._morph.ghost = ghost;
  const g = ghost.animate([
    { ...ghostBox(src.r), borderRadius: src.radius, backgroundColor: src.bg || ccs.backgroundColor },
    { ...ghostBox(card.getBoundingClientRect()), borderRadius: ccs.borderRadius, backgroundColor: ccs.backgroundColor },
  ], { duration: MORPH_OPEN_MS, easing: MORPH_EASE, fill: "forwards" });
  // Card content appears once the ghost is most of the way there (at 50 %
  // the ghost is within a few px of the card; earlier, the two show double).
  anims.push(g, card.animate(
    [{ opacity: 0 }, { opacity: 0, offset: 0.5 }, { opacity: 1 }],
    { duration: MORPH_OPEN_MS, easing: "ease-out" },
  ));
  g.onfinish = () => { ghost.remove(); modal._morph = null; };
}

// Closes the pop-up back into the source it was opened from. The source
// stays hidden until the ghost has landed on it.
function morphClose(modal) {
  const sel = stopMorph(modal) ?? modal._morphSel;
  modal._morphSel = null;
  const finish = () => {
    modal.hidden = true;
    setMorphHidden(null);
    stopMorph(modal);
  };
  if (modal.hidden || reduceMotion()) { finish(); return; }
  const card = modal.querySelector(".modal-card");
  const ccs = getComputedStyle(card);
  const dst = morphSource(sel);
  const anims = [modal.animate(
    [{ backgroundColor: getComputedStyle(modal).backgroundColor }, { backgroundColor: "rgba(0,0,0,0)" }],
    { duration: MORPH_CLOSE_MS, easing: "ease-in", fill: "forwards" },
  )];
  modal._morph = { anims, ghost: null, sel };
  if (!dst) {
    const f = card.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.96)" }],
      { duration: 200, easing: "ease-in", fill: "forwards" });
    anims.push(f);
    f.onfinish = finish;
    return;
  }
  const ghost = document.createElement("div");
  ghost.className = "morph-ghost";
  modal.prepend(ghost);
  modal._morph.ghost = ghost;
  const g = ghost.animate([
    { ...ghostBox(card.getBoundingClientRect()), borderRadius: ccs.borderRadius, backgroundColor: ccs.backgroundColor },
    { ...ghostBox(dst.r), borderRadius: dst.radius, backgroundColor: dst.bg || ccs.backgroundColor },
  ], { duration: MORPH_CLOSE_MS, easing: MORPH_EASE, fill: "forwards" });
  // Content goes first, so only the shape travels back.
  anims.push(g, card.animate(
    [{ opacity: 1 }, { opacity: 0, offset: 0.35 }, { opacity: 0 }],
    { duration: MORPH_CLOSE_MS, fill: "forwards" },
  ));
  g.onfinish = finish;
}

/* ================================================================ home */

// el.animate, or nothing when the system asks for reduced motion.
const anim = (el, frames, opts) => (el && !reduceMotion() ? el.animate(frames, opts) : null);
const POP = "cubic-bezier(.3,1.4,.5,1)";

// Pops each element in, a little after the one before it.
function popIn(els, from = 0.5, step = 25) {
  els.forEach((el, i) => anim(el, [{ opacity: 0, transform: `scale(${from})` }, { opacity: 1, transform: "none" }],
    { duration: 320, delay: Math.min(i, 12) * step, easing: POP, fill: "backwards" }));
}

/* Edit mode on/off: the ✎/✓ icon turns into the other, and the tiles'
   corner buttons pop in (grip and −, or ⏻ again), with the + square and the
   hint sliding in. */
function setEditMode(on) {
  editMode = on && cfg.devices.length > 0;
  $("#btn-edit").classList.toggle("active", editMode);
  $("#btn-edit").title = editMode ? "Done editing" : "Edit devices";
  renderHome();
  anim($(`#btn-edit ${editMode ? ".i-done" : ".i-edit"}`),
    [{ transform: "rotate(-90deg) scale(.4)", opacity: 0 }, { transform: "none", opacity: 1 }], { duration: 360, easing: POP });
  popIn($$(editMode ? "#plug-grid .drag-handle, #plug-grid .tile-minus" : "#plug-grid .power"), 0.3);
  if (editMode) {
    popIn($$("#plug-grid .add-tile"), 0.85);
    anim($("#edit-hint"), [{ opacity: 0, transform: "translateY(-6px)" }, { opacity: 1, transform: "none" }], { duration: 260, easing: "ease-out" });
  }
}

/* A group's tile, before the device tiles. Its state is worked out from
   its members (a group has no status of its own): on when any member is,
   tinted like the first member that's lit, "2 of 3 on". ⏻ turns them all
   off if any is on, else all on. Tapping it opens the light panel for the
   whole group; in edit mode it opens the group editor. */
function groupTile(g) {
  const ids = g.members.filter((id) => cfg.devices.some((d) => d.id === id));
  const sts = ids.map((id) => status[id]).filter(Boolean);
  const onCount = sts.filter((st) => st.on === true).length;
  const on = onCount > 0;
  const isBusy = ids.some((id) => busy.has(id));
  const lit = sts.find((st) => st.on === true && st.light);
  const hasLight = sts.some((st) => st.light);
  let state;
  if (!sts.length) state = isBusy ? "Checking…" : "Unknown";
  else if (sts.every((st) => !st.online)) state = "Offline";
  else state = on ? `<b>${onCount === ids.length ? "All on" : `${onCount} of ${ids.length} on`}</b>` : "All off";
  const litLights = sts.filter((st) => st.on === true && st.light);
  if (litLights.length && litLights.every((st) => st.light.circadian)) state += " · Auto";
  if (lit?.light.dimmable) state += ` · ${lit.light.shade.brightness} %`;
  const corner = editMode ? editCorner(g.id, g.name) :
    `<button class="power ${on ? "on" : ""}" data-group-power="${esc(g.id)}" ${isBusy ? "disabled" : ""}
       title="${on ? "Turn all off" : "Turn all on"}">${isBusy ? '<span class="spin"></span>' : POWER_SVG}</button>`;
  const below = editMode ? `<div class="meta">Tap to edit</div>`
    : `<div class="meta">Group · ${ids.length} device${ids.length === 1 ? "" : "s"}</div>`;
  return `
    <div class="plug group ${on && !editMode ? "on" : ""} ${hasLight && !editMode ? "has-light" : ""}" data-group="${esc(g.id)}">
      <div class="plug-top">
        <div class="plug-icon ${lit ? "lit" : ""}" ${lit ? `style="--lamp: ${shadeCss(lit.light.shade)}"` : ""}>${GROUP_SVG}</div>
        ${corner}
      </div>
      <div class="txt">
        <div class="name" title="${esc(g.name)}">${esc(g.name)}</div>
        <div class="state">${state}</div>
        ${below}
      </div>
    </div>`;
}

// ⏻ on a group tile: all off if any member is on, else all on.
async function setGroupPower(gid) {
  const g = groupById(gid);
  if (!g) return;
  const anyOn = g.members.some((id) => status[id]?.on === true);
  await Promise.all(g.members.filter((id) => cfg.devices.some((d) => d.id === id)).map((id) => setPower(id, !anyOn)));
}

/* ---------------------------------------------------- drag to reorder
   Edit mode puts a grip (.drag-handle) in each tile's corner. Modelled on
   the link editor on the TheTimeVortex website (pages/creators/edit.html):

     press the grip ─▶ a copy of the tile (the "ghost") follows the finger,
                       keeping the grab offset; the tile itself stays in the
                       grid as an empty dashed "hole" (.drag-hole)
     move ──────────▶ the tile under the finger decides where the hole goes:
                       near its middle height, the left/right half decides,
                       otherwise above/below (so it works in a grid). The
                       other tiles slide to their new places (FLIP)
                       Near the top or bottom edge the page scrolls.
     release ───────▶ the ghost glides into the hole, then the new order is
                       saved in one request (reorder_devices / reorder_groups)
     Esc ───────────▶ everything slides back and the ghost returns

   Groups and devices are sorted separately (groups stay first), so a tile
   only trades places with tiles of its own kind. Only the grip takes the
   finger (touch-action: none), so the rest of the page still scrolls.
   With the keyboard, arrow keys on a focused grip move the tile one step. */

let dragging = null; // the running drag, see startTileDrag

const tileKind = (el) => (el.dataset.group ? "group" : "tile");
const tileId = (el) => el.dataset.group || el.dataset.tile;
const kindTiles = (kind) => $$(`#plug-grid .plug[data-${kind}]`);

/* FLIP: note where every tile is (including any slide still running),
   change the DOM, then animate each tile from its old place to its new one. */
function animateTileReorder(mutate) {
  const tiles = $$("#plug-grid .plug");
  const before = new Map(tiles.map((el) => [el, el.getBoundingClientRect()]));
  mutate();
  for (const el of tiles) {
    el.getAnimations().forEach((a) => a.cancel());
    const a = before.get(el), b = el.getBoundingClientRect();
    const dx = a.left - b.left, dy = a.top - b.top;
    if (!dx && !dy) continue;
    el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }],
      { duration: reduceMotion() ? 0 : 240, easing: "cubic-bezier(.2,0,0,1)" });
  }
}

// Where the hole goes when the finger is over `target`: before it, or before
// its next sibling. Same rule as the website.
function dropReference(target, x, y) {
  const r = target.getBoundingClientRect();
  const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
  const sameRow = Math.abs(y - cy) <= r.height * 0.35;
  const after = sameRow ? x > cx : y > cy;
  return after ? target.nextElementSibling : target;
}

function startTileDrag(tile, e) {
  const r = tile.getBoundingClientRect();
  const ghost = tile.cloneNode(true);
  ghost.classList.add("drag-ghost");
  ghost.removeAttribute("data-tile");
  ghost.removeAttribute("data-group");
  Object.assign(ghost.style, { width: `${r.width}px`, height: `${r.height}px` });
  document.body.append(ghost);
  dragging = {
    tile, ghost, kind: tileKind(tile),
    order: kindTiles(tileKind(tile)).map(tileId), // to tell if anything changed
    all: $$("#plug-grid .plug"),                  // to put it all back on Esc
    dx: e.clientX - r.left, dy: e.clientY - r.top,
    x: e.clientX, y: e.clientY, scroll: null,
  };
  moveGhost();
  if (!reduceMotion()) ghost.animate([{ scale: 1 }, { scale: 1.05 }], { duration: 160, easing: "ease-out" });
  tile.classList.add("drag-hole");
  document.body.classList.add("reordering");
  document.addEventListener("pointermove", onTileDragMove);
  document.addEventListener("pointerup", onTileDragEnd);
  document.addEventListener("pointercancel", onTileDragEnd);
  document.addEventListener("keydown", onTileDragKey, true);
}

function moveGhost() {
  const d = dragging;
  d.ghost.style.transform = `translate3d(${d.x - d.dx}px, ${d.y - d.dy}px, 0)`;
}

// Scroll while the finger is near the top or bottom (on phones, the top of
// the tab bar counts as the bottom). Keeps going while it's held there.
function autoScroll() {
  const d = dragging;
  if (!d) return;
  const edge = 70, maxStep = 18;
  const nav = matchMedia("(max-width: 720px)").matches ? $(".nav").getBoundingClientRect().top : innerHeight;
  const bottom = Math.min(innerHeight, nav);
  let step = 0;
  if (d.y < edge) step = -Math.ceil(((edge - d.y) / edge) * maxStep);
  else if (d.y > bottom - edge) step = Math.ceil(((d.y - (bottom - edge)) / edge) * maxStep);
  if (!step) { d.scroll = null; return; }
  window.scrollBy(0, step);
  placeHole();
  d.scroll = requestAnimationFrame(autoScroll);
}

// Moves the hole to wherever the finger is now.
function placeHole() {
  const d = dragging;
  const target = document.elementFromPoint(d.x, d.y)?.closest("#plug-grid .plug");
  if (!target || target === d.tile || tileKind(target) !== d.kind) return;
  const ref = dropReference(target, d.x, d.y);
  // Before itself or before its own next tile = where it already is.
  if (ref === d.tile || ref === d.tile.nextElementSibling) return;
  // Groups come first in the grid: dropping after the last group gives the
  // first device tile as ref, which still keeps the hole among the groups.
  animateTileReorder(() => $("#plug-grid").insertBefore(d.tile, ref));
}

function onTileDragMove(e) {
  const d = dragging;
  if (!d) return;
  d.x = e.clientX;
  d.y = e.clientY;
  moveGhost();
  placeHole();
  if (!d.scroll) d.scroll = requestAnimationFrame(autoScroll);
}

// Escape: everything back where it was.
function onTileDragKey(e) {
  if (e.key !== "Escape" || !dragging) return;
  e.preventDefault();
  e.stopPropagation();
  const all = dragging.all;
  animateTileReorder(() => all.forEach((el) => $("#plug-grid").append(el)));
  onTileDragEnd(null, true);
}

// Release (or Esc): glide the ghost into the hole, then save if the order changed.
function onTileDragEnd(_e, cancelled = false) {
  const d = dragging;
  if (!d) return;
  document.removeEventListener("pointermove", onTileDragMove);
  document.removeEventListener("pointerup", onTileDragEnd);
  document.removeEventListener("pointercancel", onTileDragEnd);
  document.removeEventListener("keydown", onTileDragKey, true);
  if (d.scroll) cancelAnimationFrame(d.scroll);
  const to = d.tile.getBoundingClientRect();
  const land = () => {
    d.ghost.remove();
    d.tile.classList.remove("drag-hole");
    document.body.classList.remove("reordering");
    dragging = null;
    const order = kindTiles(d.kind).map(tileId);
    if (!cancelled && order.join() !== d.order.join()) saveTileOrder(d.kind, order);
    else renderHome(); // catch up on anything that changed meanwhile
  };
  if (reduceMotion()) return land();
  d.ghost.animate([
    { transform: d.ghost.style.transform, scale: 1.05 },
    { transform: `translate3d(${to.left}px, ${to.top}px, 0)`, scale: 1 },
  ], { duration: 220, easing: "cubic-bezier(.2,.9,.25,1)", fill: "forwards" }).onfinish = land;
}

// On a room's tab the order is the room's own: the moved kind in its new
// order, the other kind as it was (groups still first).
async function saveTileOrder(kind, ids) {
  const room = openRoom();
  try {
    if (room) {
      const other = kindTiles(kind === "group" ? "tile" : "group").map(tileId);
      cfg = await invoke("reorder_room", { id: room.id, ids: kind === "group" ? [...ids, ...other] : [...other, ...ids] });
    } else {
      cfg = await invoke(kind === "group" ? "reorder_groups" : "reorder_devices", { ids });
    }
  } catch (e) {
    toast(errText(e), true);
  }
  renderHome(); // also puts things back if saving failed
}

// Arrow keys on a focused grip: one step earlier (←/↑) or later (→/↓).
function moveTileByKey(handle, key) {
  const tile = handle.closest(".plug");
  const kind = tileKind(tile);
  const list = kindTiles(kind);
  const i = list.indexOf(tile);
  const j = i + (key === "ArrowLeft" || key === "ArrowUp" ? -1 : 1);
  if (j < 0 || j >= list.length) return;
  const ids = list.map(tileId);
  [ids[i], ids[j]] = [ids[j], ids[i]];
  animateTileReorder(() => $("#plug-grid").insertBefore(tile, j < i ? list[j] : list[j].nextElementSibling));
  const id = tileId(tile);
  saveTileOrder(kind, ids).then(() => $(`#plug-grid .plug[data-${kind}="${CSS.escape(id)}"] .drag-handle`)?.focus());
}

function wireTileDrag() {
  const grid = $("#plug-grid");
  grid.addEventListener("pointerdown", (e) => {
    const h = e.target.closest(".drag-handle");
    if (!h || e.button !== 0 || dragging) return;
    e.preventDefault();
    startTileDrag(h.closest(".plug"), e);
  });
  grid.addEventListener("keydown", (e) => {
    const h = e.target.closest(".drag-handle");
    if (!h || !["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(e.key)) return;
    e.preventDefault();
    moveTileByKey(h, e.key);
  });
}

/* ---------------------------------------------------- rooms
   A room is its own tab on Home, only for organizing: name + members
   (group and device IDs, in the room's own tile order). An item is in one
   room at most. The Home tab shows everything in the Home order; a room's
   tab shows its items in its own order (groups still first). The tab row
   only shows once a room exists; the open tab is remembered. */

let homeTab = localStorage.getItem("home-tab") || ""; // room ID, "" = Home
let shownTiles = null;       // { key: tab, ids } of the last Home draw, to spot new tiles

const roomById = (rid) => (cfg.rooms || []).find((r) => r.id === rid);
// The open room, or null on the Home tab (also when the saved room is gone).
const openRoom = () => roomById(homeTab) || null;

// The tab order: Home, then the rooms.
const tabIndex = (rid) => (rid ? (cfg.rooms || []).findIndex((r) => r.id === rid) + 1 : 0);

/* Switching tabs: the open tab slides over (renderRoomTabs), and the new
   tab's tiles come in from the side it's on, a little staggered. */
function setHomeTab(rid) {
  if (rid === homeTab) return;
  const dir = Math.sign(tabIndex(rid) - tabIndex(homeTab)) || 1;
  homeTab = rid;
  localStorage.setItem("home-tab", rid);
  const r = openRoom();
  log("DEBUG", `Home tab: ${r ? r.name : "Home"}`);
  renderHome();
  $$("#plug-grid > *, #room-empty:not([hidden])").forEach((el, i) => anim(el,
    [{ opacity: 0, transform: `translateX(${dir * 28}px)` }, { opacity: 1, transform: "none" }],
    { duration: 300, delay: Math.min(i, 10) * 22, easing: "cubic-bezier(.2,.9,.25,1)", fill: "backwards" }));
}

// The open tab's tiles: groups first, then devices, each in the tab's order.
function tabItems() {
  const r = openRoom();
  if (!r) return { groups: cfg.groups || [], devices: cfg.devices };
  return {
    groups: r.members.map(groupById).filter(Boolean),
    devices: r.members.map((id) => cfg.devices.find((d) => d.id === id)).filter(Boolean),
  };
}

// Every device the open tab covers: its devices plus its groups' members.
// The banner and All off / All on work on these.
function tabDevices() {
  const { groups, devices } = tabItems();
  if (!openRoom()) return devices;
  const ids = new Set([...devices.map((d) => d.id), ...groups.flatMap((g) => g.members)]);
  return cfg.devices.filter((d) => ids.has(d.id));
}

let shownRooms = null;       // room IDs the tab row showed last time (new ones grow in)

function renderRoomTabs() {
  const rooms = cfg.rooms || [];
  const box = $("#room-tabs");
  const wasHidden = box.hidden;
  box.hidden = !rooms.length;
  if (!rooms.length) { shownRooms = new Set(); return; }
  const cur = openRoom()?.id || "";
  // The indicator stays (it slides from where it is). The tabs are only
  // redrawn when the rooms or their names change, so a tab that's growing
  // in isn't replaced halfway; otherwise just the active one moves.
  let ind = $("#tab-ind");
  if (!ind) { ind = document.createElement("span"); ind.id = "tab-ind"; ind.className = "tab-ind"; box.append(ind); }
  const sig = JSON.stringify(rooms.map((r) => [r.id, r.name]));
  if (box.dataset.sig !== sig) {
    box.dataset.sig = sig;
    $$(".room-tab", box).forEach((b) => b.remove());
    box.insertAdjacentHTML("beforeend", `<button class="room-tab" data-tab=""><span>Home</span></button>` +
      rooms.map((r) => `<button class="room-tab" data-tab="${esc(r.id)}" data-room="${esc(r.id)}"
        title="${esc(r.name)}"><span>${esc(r.name)}</span></button>`).join(""));
  }
  $$(".room-tab", box).forEach((b) => b.classList.toggle("active", b.dataset.tab === cur));
  const active = $(".room-tab.active", box);
  active.scrollIntoView({ block: "nearest", inline: "nearest" });
  // New tabs (a room just made) open up from nothing; the indicator waits
  // for them so it lands on the final spot.
  const fresh = shownRooms && !wasHidden ? rooms.filter((r) => !shownRooms.has(r.id)) : [];
  shownRooms = new Set(rooms.map((r) => r.id));
  for (const r of fresh) {
    const b = $(`.room-tab[data-room="${CSS.escape(r.id)}"]`, box);
    anim(b, [{ maxWidth: "0px", paddingLeft: "0px", paddingRight: "0px", opacity: 0 }, { maxWidth: `${b.offsetWidth}px`, opacity: 1 }],
      { duration: 320, easing: "cubic-bezier(.2,.9,.25,1)" });
  }
  // Looked up again when it runs: the tabs may have been redrawn meanwhile.
  const place = () => { const a = $(".room-tab.active", box); if (a) slideIndicator(ind, box, a, !wasHidden, false); };
  if (fresh.length && !reduceMotion()) setTimeout(place, 320); else place();
}

function renderHome() {
  const all = cfg.devices;
  const room = openRoom();
  const { groups, devices: devs } = tabItems();
  const covered = tabDevices();
  const emptyRoom = !!room && !groups.length && !devs.length;
  renderRoomTabs();
  $("#home-empty").hidden = all.length > 0;
  // An empty room shows a hint, except in edit mode, where the + square is.
  $("#plug-grid").hidden = all.length === 0 || (emptyRoom && !editMode);
  $("#room-empty").hidden = !emptyRoom || editMode;
  $("#home-actions").hidden = editMode;
  $("#edit-hint").hidden = !editMode;
  $("#edit-hint").textContent = room
    ? "Tap a tile to edit it, − to take it out of this room, + to add more. Drag the grip to change the order here. Tap this room's tab again to rename or remove it."
    : "Tap a tile to edit or remove it. Drag the grip in its corner to change the order.";
  $("#plug-grid").classList.toggle("editing", editMode);

  // Not while a tile is being dragged: that would throw away the tile under
  // the finger. The drop renders everything again.
  const before = shownTiles;
  const addTile = room && editMode
    ? `<button type="button" class="add-tile" id="room-add-tile" title="Add devices and groups to this room">${PLUS_SVG}<span>Add to room</span></button>`
    : "";
  if (!dragging) $("#plug-grid").innerHTML = groups.map(groupTile).join("") + devs.map((d) => {
    const st = status[d.id];
    const isBusy = busy.has(d.id);
    const on = st?.on === true;
    const offline = st && !st.online;
    let state;
    if (!st) state = isBusy ? "Checking…" : "Unknown";
    else if (offline) state = "Offline";
    else state = on ? "<b>On</b>" : "Off";
    const L = st?.online ? st.light : null;
    if (on && L?.circadian) state += " · Auto";
    if (on && L?.dimmable) state += ` · ${L.shade.brightness} %`;
    if (st?.online && st.power != null) state += ` · ${st.power.toFixed(1)} W`;
    // Tuya shows its protocol version, Kasa the model the device reports.
    const tuyaVer = st?.version || (d.version !== "auto" ? d.version : "");
    const extra = d.protocol === "tuya" ? (tuyaVer ? `v${tuyaVer}` : "") : st?.model || "";
    const meta = [d.ip || "no IP", d.protocol ? `${protoName(d.protocol)}${extra ? " " + extra : ""}` : null].filter(Boolean).join(" · ");
    const icon = ["bulb", "strip"].includes(st?.kind) ? BULB_SVG : OUTLET_SVG;
    // Edit mode: the drag handle instead of the power button, and what's still missing.
    const missing = !d.protocol ? ["a protocol"] : [d.protocol === "tuya" && !d.key && "local key", !d.ip && "IP address"].filter(Boolean);
    const corner = editMode
      ? editCorner(d.id, label(d))
      : `<button class="power ${on ? "on" : ""}" data-id="${esc(d.id)}" ${isBusy ? "disabled" : ""}
           title="${on ? "Turn off" : "Turn on"}">${isBusy ? '<span class="spin"></span>' : POWER_SVG}</button>`;
    const below = editMode
      ? (missing.length ? `<div class="warnline">Needs ${missing.join(" and ")}</div>` : `<div class="meta">Tap to edit</div>`)
      : `${meta ? `<div class="meta">${esc(meta)}</div>` : ""}
         ${offline && st.error ? `<div class="err" title="${esc(st.error)}">${esc(st.error)}</div>` : ""}`;
    return `
      <div class="plug ${on && !editMode ? "on" : ""} ${offline ? "offline" : ""} ${L && !editMode ? "has-light" : ""}" data-tile="${esc(d.id)}">
        <div class="plug-top">
          <div class="plug-icon ${on && L ? "lit" : ""}" ${on && L ? `style="--lamp: ${shadeCss(L.shade)}"` : ""}>${icon}</div>
          ${corner}
        </div>
        <div class="txt">
          <div class="name" title="${esc(label(d))}">${esc(label(d))}</div>
          <div class="state">${state}</div>
          ${below}
        </div>
      </div>`;
  }).join("") + addTile;

  // Tiles that weren't on this tab last time (just added, or added to this
  // room) pop in. Not on the first draw or right after switching tabs.
  if (!dragging) {
    const ids = $$("#plug-grid .plug").map((el) => tileKind(el) + ":" + tileId(el));
    const key = (room?.id || "") + "|";
    if (before && before.key === key) popIn($$("#plug-grid .plug").filter((_, i) => !before.ids.has(ids[i])), 0.6, 40);
    shownTiles = { key, ids: new Set(ids) };
  }

  // The online pill is about every device; All off / All on about the open tab.
  const allKnown = all.filter((d) => status[d.id]);
  const online = allKnown.filter((d) => status[d.id].online).length;
  const pill = $("#online-pill");
  pill.classList.remove("ok", "warn", "bad");
  if (!all.length) pill.lastElementChild.textContent = "No devices";
  else if (!allKnown.length) pill.lastElementChild.textContent = "Checking…";
  else {
    pill.lastElementChild.textContent = online === all.length ? "Online" : `${online} of ${all.length} online`;
    pill.classList.add(online === all.length ? "ok" : online ? "warn" : "bad");
  }

  ["#btn-refresh", "#btn-edit"].forEach((s) => ($(s).disabled = !all.length));
  ["#btn-all-on", "#btn-all-off"].forEach((s) => ($(s).disabled = !covered.length));
}

async function refreshOne(id) {
  busy.add(id);
  renderHome();
  try { status[id] = await invoke("device_status", { id }); }
  catch (e) { status[id] = { id, online: false, error: errText(e) }; }
  finally { busy.delete(id); }
  renderHome();
  if (panelIds().includes(id)) renderLightPanel();
}

async function refreshAll() {
  if (!cfg.devices.length) return;
  log("DEBUG", `Refreshing ${cfg.devices.length} device(s)`);
  await Promise.all(cfg.devices.map((d) => refreshOne(d.id)));
  const down = cfg.devices.filter((d) => status[d.id] && !status[d.id].online).length;
  log(down ? "INFO" : "DEBUG", `Refresh done: ${cfg.devices.length - down} reachable, ${down} not`);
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
  // Devices that can be reached once their IP is right (Tuya needs its key too).
  const down = cfg.devices.filter((d) => (d.protocol === "kasa" || d.key) && status[d.id] && !status[d.id].online);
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
  if (mins > 0) scanTimer = setInterval(autoScan, mins * 60 * 1000);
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

// All off / All on in the banner: the open tab's devices only.
async function setAll(on) {
  const room = openRoom();
  const devs = tabDevices();
  if (!devs.length) return;
  if (!on && cfg.settings.confirm_all_off) {
    const text = room ? `This switches off the ${devs.length} device(s) in ${room.name}.` : `This switches off all ${devs.length} device(s).`;
    if (!(await confirmBox(room ? "Turn this room off?" : "Turn everything off?", text, "Turn off"))) return;
  }
  log("INFO", `All ${on ? "on" : "off"}: ${devs.length} device(s)${room ? ` in ${room.name}` : ""}`);
  await Promise.all(devs.map((d) => setPower(d.id, on)));
  lastRefresh = new Date();
  renderHome();
}

/* ================================================================ lights
   Brightness, white temperature and color for lights that report them
   (Kasa bulbs so far). Tapping a light's tile opens the panel. */

let lightId = null;         // device shown in the light panel, or null
let lightGroup = null;      // group shown in the light panel instead, or null

const groupById = (gid) => (cfg.groups || []).find((g) => g.id === gid);
const panelOpen = () => !!(lightId || lightGroup);

// Saved devices the light panel controls: its light, or the group's members.
function panelIds() {
  const ids = lightGroup ? groupById(lightGroup)?.members || [] : lightId ? [lightId] : [];
  return ids.filter((id) => cfg.devices.some((d) => d.id === id));
}
// Of those, the ones that are lights (power goes to all, light changes to these).
const panelLightIds = () => panelIds().filter((id) => status[id]?.light);

/* What the panel shows, merged over its lights. For one light that's just
   the light. For a group:
   - the setting shown is the first member that's on (else the first one),
   - a control is only shown if every light has it (dimmable, color, temp),
   - the temperature range is the part all of them support,
   - favourites are per bulb, so a group has none,
   - it's on when any member is on, and busy while any member is.
   null when there's no light to control (closes the panel). */
function panelState() {
  const ids = panelIds();
  const lights = panelLightIds().map((id) => ({ id, st: status[id] }));
  if (!lights.length) return null;
  const lead = lights.find((x) => x.st.on === true) || lights[0];
  const Ls = lights.map((x) => x.st.light);
  const L = {
    ...lead.st.light,
    dimmable: Ls.every((l) => l.dimmable),
    color: Ls.every((l) => l.color),
    temp: Ls.every((l) => l.temp),
    temp_min: Math.max(...Ls.map((l) => l.temp_min)),
    temp_max: Math.min(...Ls.map((l) => l.temp_max)),
    presets: lightGroup ? [] : lead.st.light.presets,
    // Auto counts as on only when every light is in it.
    circadian: Ls.every((l) => l.circadian),
  };
  // The bulb's automatic mode: tested on KL125 bulbs, needs adjustable white.
  const autoOk = lights.every((x) => x.st.kind === "bulb" && x.st.light.temp);
  const g = lightGroup && groupById(lightGroup);
  const name = g ? g.name : label(cfg.devices.find((d) => d.id === lightId));
  return { L, name, autoOk, on: ids.some((id) => status[id]?.on === true), busy: ids.some((id) => busy.has(id)) };
}

// Sends a light change to everything in the panel, all at once.
const panelSetLight = (change) => Promise.all(panelLightIds().map((id) => setLight(id, change)));

// Approximate RGB of a white light at this color temperature (kelvin).
// Tanner Helland's curve fit; good enough for a swatch.
function kelvinRgb(k) {
  const t = k / 100;
  const clamp = (v) => Math.max(0, Math.min(255, Math.round(v)));
  const r = t <= 66 ? 255 : clamp(329.7 * (t - 60) ** -0.1332);
  const g = t <= 66 ? clamp(99.47 * Math.log(t) - 161.12) : clamp(288.12 * (t - 60) ** -0.0755);
  const b = t >= 66 ? 255 : t <= 19 ? 0 : clamp(138.52 * Math.log(t - 10) - 305.04);
  return `rgb(${r}, ${g}, ${b})`;
}

// CSS color for a light setting: white at its temperature, or its hue.
// color_temp 0 means color mode.
const shadeCss = (sh) => sh.color_temp > 0 ? kelvinRgb(sh.color_temp) : `hsl(${sh.hue} ${sh.saturation}% ${100 - sh.saturation / 2}%)`;

function openLight(id) {
  if (!status[id]?.light) return;
  lightId = id;
  lightGroup = null;
  showLightPanel(`.plug[data-tile="${CSS.escape(id)}"]`);
}

// Opens the panel for a whole group. Only if at least one member is a
// light that has answered; a group of plugs has only its ⏻.
function openGroupLight(gid) {
  lightGroup = gid;
  lightId = null;
  if (!panelState()) { lightGroup = null; return; }
  showLightPanel(`.plug[data-group="${CSS.escape(gid)}"]`);
}

function showLightPanel(fromSel) {
  delete $("#lp-modes").dataset.mode; // start on the tab the bulb is in
  $("#light-modal").hidden = false;
  renderLightPanel(); // fill it first, so the morph knows the card's final size
  morphOpen($("#light-modal"), fromSel);
}

function closeLight() {
  lightId = null;
  lightGroup = null;
  morphClose($("#light-modal")); // shrinks back into the tile, then hides
}

function renderLightPanel() {
  if (!panelOpen()) return;
  const p = panelState();
  if (!p) { closeLight(); return; }
  const L = p.L;
  const sh = L.shade;
  const white = sh.color_temp > 0;
  const on = p.on;
  $("#lp-name").textContent = p.name;
  $("#lp-dot").style.background = on ? shadeCss(sh) : "transparent";
  const pw = $("#lp-power");
  pw.classList.toggle("on", on);
  pw.innerHTML = p.busy ? '<span class="spin"></span>' : POWER_SVG;
  pw.disabled = p.busy;

  // Auto (circadian). While a change is going out, the switch keeps the
  // position it was flipped to rather than the old status.
  $("#lp-auto-row").hidden = !p.autoOk;
  const auto = $("#lp-auto");
  if (!p.busy) auto.checked = L.circadian;
  $("#lp-auto-row").classList.toggle("on", auto.checked);
  $("#lp-auto-sub").textContent = L.circadian && on
    ? `Now ${white ? `${sh.color_temp} K` : "color"} · ${sh.brightness} %. Any change below ends it.`
    : "Follows the time of day";

  $("#lp-bright-row").hidden = !L.dimmable;
  if (!pickerDragging && !live.busy) { // the picker moves it while dragging
    $("#lp-bright").value = sh.brightness;
    $("#lp-bright-val").textContent = `${sh.brightness} %`;
  }

  // White / Color tabs only when the light can do both.
  $("#lp-modes").hidden = !(L.temp && L.color);
  const mode = $("#lp-modes").dataset.mode || (white || !L.color ? "white" : "color");
  $$("#lp-modes .pill").forEach((b) => b.classList.toggle("active", b.dataset.mode === mode));
  $("#lp-white").hidden = !L.temp || mode !== "white";
  $("#lp-color").hidden = !L.color || mode !== "color";

  const temp = $("#lp-temp");
  temp.min = L.temp_min;
  temp.max = L.temp_max;
  temp.value = white ? sh.color_temp : Math.round((L.temp_min + L.temp_max) / 2);
  $("#lp-temp-val").textContent = white ? `${sh.color_temp} K` : "—";
  temp.style.setProperty("--warm", kelvinRgb(L.temp_min));
  temp.style.setProperty("--cool", kelvinRgb(L.temp_max));
  // The picker shows the bulb's state, except while it's being dragged or
  // its changes are still going out: then it shows what the finger says,
  // and a reply for an older position mustn't pull the thumb back.
  pickDimmable = L.dimmable;
  if (!pickerDragging && !live.busy) {
    pick.h = sh.hue;
    pick.s = sh.saturation;
    pick.b = sh.brightness;
    renderPicker();
  }

  $("#lp-presets-row").hidden = !L.presets.length;
  $("#lp-presets").innerHTML = L.presets.map((p, i) =>
    `<button class="preset" data-preset="${i}" style="--c: ${shadeCss(p)}" title="${p.color_temp > 0 ? `${p.color_temp} K` : `Hue ${p.hue}°`}, ${p.brightness} %"></button>`).join("");
}

// Send a change; fields left out stay as they are. The bulb also turns on.
async function setLight(id, change) {
  busy.add(id);
  renderHome();
  renderLightPanel();
  try {
    const st = await invoke("set_light", { id, change });
    status[id] = st;
    if (!st.online) toast(`${label(cfg.devices.find((d) => d.id === id) || { id })}: ${st.error}`, true);
  } catch (e) {
    toast(errText(e), true);
  } finally {
    busy.delete(id);
    renderHome();
    renderLightPanel();
  }
}

/* ---------------------------------------------------- color picker
   A square and a strip, like a paint program's picker:

     square: left → right = saturation 0 → 100 %  (white/grey → full color)
             top → bottom = brightness 100 → 1 %  (a bulb can't show black:
                                                   0 would be off, so 1 %)
     strip:  top → bottom = hue 360° → 0°         (red, magenta, blue, cyan,
                                                   green, yellow, red)

   Both are drawn with CSS gradients (see .pk-square / .pk-hue); only the
   square's --hue changes. Dragging updates the thumbs every frame, and the
   bulb follows live, but setLightLive() never has more than one request
   out: while one is on its way, only the newest position is kept and sent
   next, at most every LIVE_GAP_MS. A slow bulb therefore gets fewer,
   newer requests instead of a growing queue. */

const pick = { h: 0, s: 100, b: 100 }; // what the picker shows
let pickDimmable = true;               // false: the square's up-down does nothing
let pickerDragging = false;
const LIVE_GAP_MS = 120;
const live = { busy: false, next: null };
const clamp01 = (v) => Math.max(0, Math.min(1, v));

// HSV (h 0–360, s and v 0–1) as a CSS color, for the thumb's fill.
function hsvCss(h, s, v) {
  const l = v * (1 - s / 2);
  const sl = l === 0 || l === 1 ? 0 : (v - l) / Math.min(l, 1 - l);
  return `hsl(${h} ${Math.round(sl * 100)}% ${Math.round(l * 100)}%)`;
}

function renderPicker() {
  const sq = $("#pk-square");
  sq.style.setProperty("--hue", pick.h);
  sq.classList.toggle("no-dim", !pickDimmable);
  const v = pickDimmable ? pick.b / 100 : 1;
  const t = $("#pk-sv-thumb");
  t.style.left = `${pick.s}%`;
  t.style.top = `${(1 - v) * 100}%`;
  t.style.background = hsvCss(pick.h, pick.s / 100, v);
  const ht = $("#pk-hue-thumb");
  ht.style.top = `${(1 - pick.h / 360) * 100}%`;
  ht.style.background = `hsl(${pick.h} 100% 50%)`;
  sq.setAttribute("aria-valuetext", `Saturation ${pick.s} %, brightness ${pick.b} %`);
  $("#pk-hue").setAttribute("aria-valuenow", pick.h);
  $("#lp-color-val").textContent = `${pick.h}° · ${pick.s} %`;
}

// The change for the bulb from the picker's current position.
const pickChange = () => ({
  hue: pick.h, saturation: pick.s, ...(pickDimmable ? { brightness: pick.b } : {}),
});

// Sends a change while the picker moves (see the comment above). No
// spinner: the thumb already shows where it's going.
// ids: one light, or a group's lights (sent to all at once, and the next
// change waits for every one of them).
async function setLightLive(ids, change) {
  if (live.busy) { live.next = { ids, change }; return; }
  live.busy = true;
  const started = Date.now();
  await Promise.all(ids.map(async (id) => {
    try {
      const st = await invoke("set_light", { id, change });
      status[id] = st;
      if (!st.online) toast(`${label(cfg.devices.find((d) => d.id === id) || { id })}: ${st.error}`, true);
    } catch (e) {
      toast(errText(e), true);
    }
  }));
  const wait = LIVE_GAP_MS - (Date.now() - started);
  if (wait > 0) await new Promise((r) => setTimeout(r, wait));
  live.busy = false;
  if (live.next) {
    const n = live.next;
    live.next = null;
    return setLightLive(n.ids, n.change);
  }
  renderHome();
  renderLightPanel();
}

function pickerMoved() {
  renderPicker();
  if (pickDimmable) {
    $("#lp-bright").value = pick.b;
    $("#lp-bright-val").textContent = `${pick.b} %`;
  }
  if (panelOpen()) setLightLive(panelLightIds(), pickChange());
}

// Pointer dragging on el: onMove gets the position as 0–1 fractions.
// Pointer capture keeps the drag going when the finger leaves the box;
// touch-action: none (CSS) stops Android scrolling the sheet instead.
function dragArea(el, onMove) {
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    el.focus({ preventScroll: true });
    el.setPointerCapture(e.pointerId);
    pickerDragging = true;
    el.classList.add("dragging");
    const move = (ev) => {
      const r = el.getBoundingClientRect();
      onMove(clamp01((ev.clientX - r.left) / r.width), clamp01((ev.clientY - r.top) / r.height));
    };
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      el.classList.remove("dragging");
      pickerDragging = false;
    };
    move(e);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  });
}

function wirePicker() {
  dragArea($("#pk-square"), (x, y) => {
    const s = Math.round(x * 100);
    const b = pickDimmable ? Math.max(1, Math.round((1 - y) * 100)) : pick.b;
    if (s === pick.s && b === pick.b) return;
    pick.s = s;
    pick.b = b;
    pickerMoved();
  });
  dragArea($("#pk-hue"), (_x, y) => {
    const h = Math.round((1 - y) * 360);
    if (h === pick.h) return;
    pick.h = h;
    pickerMoved();
  });
  // Keys: ←/→ saturation and ↑/↓ brightness on the square, ↑/↓ hue on the
  // strip; Shift moves 10 instead of 2.
  $("#pk-square").addEventListener("keydown", (e) => {
    const step = e.shiftKey ? 10 : 2;
    const k = e.key;
    if (k === "ArrowLeft" || k === "ArrowRight") pick.s = Math.max(0, Math.min(100, pick.s + (k === "ArrowRight" ? step : -step)));
    else if ((k === "ArrowUp" || k === "ArrowDown") && pickDimmable) pick.b = Math.max(1, Math.min(100, pick.b + (k === "ArrowUp" ? step : -step)));
    else return;
    e.preventDefault();
    pickerMoved();
  });
  $("#pk-hue").addEventListener("keydown", (e) => {
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    const step = e.shiftKey ? 10 : 2;
    pick.h = (pick.h + (e.key === "ArrowUp" ? step : -step) + 360) % 360;
    pickerMoved();
  });
}

function wireLightPanel() {
  $("#lp-close").onclick = closeLight;
  $("#light-modal").addEventListener("click", (e) => { if (e.target.id === "light-modal") closeLight(); });
  $("#lp-power").onclick = async () => {
    const p = panelOpen() && panelState();
    if (!p) return;
    // A group goes all off if anything in it is on, else all on.
    await Promise.all(panelIds().map((id) => setPower(id, !p.on)));
    renderLightPanel();
  };
  // Labels follow the slider while dragging; the bulb gets one request when it's let go.
  $("#lp-bright").oninput = (e) => ($("#lp-bright-val").textContent = `${e.target.value} %`);
  $("#lp-temp").oninput = (e) => ($("#lp-temp-val").textContent = `${e.target.value} K`);
  $("#lp-bright").addEventListener("input", (e) => {
    // The square's up-down is brightness too: move its thumb along.
    pick.b = Number(e.target.value);
    renderPicker();
  });
  // Auto on/off. Off keeps the light as it looks now (see kasa::set_light).
  $("#lp-auto").onchange = (e) => {
    $("#lp-auto-row").classList.toggle("on", e.target.checked);
    panelSetLight({ circadian: e.target.checked });
  };
  $("#lp-bright").onchange = (e) => panelSetLight({ brightness: Number(e.target.value) });
  $("#lp-temp").onchange = (e) => panelSetLight({ color_temp: Number(e.target.value) });
  wirePicker();
  $("#lp-modes").addEventListener("click", (e) => {
    const b = e.target.closest("[data-mode]");
    if (!b || !panelOpen()) return;
    $("#lp-modes").dataset.mode = b.dataset.mode;
    renderLightPanel();
    // Switching tabs also switches the bulb, using the slider's current value.
    if (b.dataset.mode === "white") panelSetLight({ color_temp: Number($("#lp-temp").value) });
    else panelSetLight({ hue: pick.h, saturation: pick.s || 100 });
  });
  $("#lp-presets").addEventListener("click", (e) => {
    const b = e.target.closest("[data-preset]");
    const p = b && panelOpen() && panelState()?.L.presets[Number(b.dataset.preset)];
    if (!p) return;
    $("#lp-modes").dataset.mode = p.color_temp > 0 ? "white" : "color";
    panelSetLight(p.color_temp > 0
      ? { brightness: p.brightness, color_temp: p.color_temp }
      : { brightness: p.brightness, hue: p.hue, saturation: p.saturation });
  });
}

/* ================================================================ devices
   Managed from Home: the ＋ sheet (scan / add manually) and the editor pop-up. */

// Closes a pop-up at once, without the morph (when another opens instead).
function closeNow(modal) {
  stopMorph(modal);
  modal._morphSel = null;
  modal.hidden = true;
  setMorphHidden(null);
}

// The Add sheet grows out of the + it was opened from.
function openAddSheet(from = "#btn-add-sheet") {
  morphOpen($("#add-modal"), from);
}

// `animate`: Close / a click outside shrink it back into the +; opening an
// editor from it just swaps it out.
function closeAddSheet(animate = false) {
  if (animate) morphClose($("#add-modal")); else if (!$("#add-modal").hidden) closeNow($("#add-modal"));
  $("#scan-results").hidden = true;
  $("#scan-results").innerHTML = "";
  lastFound = [];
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
  morphOpen($("#editor-modal"), id && editMode ? `#plug-grid [data-tile="${CSS.escape(id)}"]` : null);
  (id ? f.name : f.id).focus();
}

// Show only the fields that belong to the chosen protocol.
function showProtocolFields() {
  const p = $("#editor").protocol.value;
  $$("#editor [data-only]").forEach((el) => (el.hidden = el.dataset.only !== p));
  $("#editor-hint").hidden = !!p;
}

// Kasa: ask the device at the typed IP for its ID and name.
async function kasaLookup() {
  const f = $("#editor");
  await withSpinner($("#btn-kasa-lookup"), async () => {
    try {
      const r = await invoke("kasa_lookup", { ip: f.ip.value });
      f.id.value = r.id;
      if (!f.name.value.trim()) f.name.value = r.name;
      toast(`Found ${r.model || "a Kasa device"}${r.name ? ` "${r.name}"` : ""}`);
    } catch (e) {
      toast(errText(e), true);
    }
  });
}

function closeEditor() {
  editingId = null;
  morphClose($("#editor-modal"));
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

/* ---------------------------------------------------- group editor
   New group from the ＋ sheet, or tap a group tile in edit mode. A name
   and a checklist of the saved devices (lights first, since that's what
   groups are mostly for). The backend makes the ID and checks the rest. */

let editingGroup = null; // ID of the group in the editor; "" = new

function openGroupEditor(gid) {
  closeAddSheet();
  editingGroup = gid || "";
  const g = groupById(gid) || { name: "", members: [] };
  const f = $("#group-form");
  f.name.value = g.name;
  const isLight = (d) => !!status[d.id]?.light || ["bulb", "strip"].includes(status[d.id]?.kind);
  const devs = [...cfg.devices].sort((a, b) => isLight(b) - isLight(a));
  $("#group-members").innerHTML = devs.map((d) => `
    <label class="check member">
      <input type="checkbox" value="${esc(d.id)}" ${g.members.includes(d.id) ? "checked" : ""}><span></span>
      <div class="m-name">${esc(label(d))}</div><small>${isLight(d) ? "Light" : "Device"}</small>
    </label>`).join("");
  $("#group-title").textContent = gid ? "Edit group" : "New group";
  $("#gr-remove").hidden = !gid;
  morphOpen($("#group-modal"), gid && editMode ? `#plug-grid [data-group="${CSS.escape(gid)}"]` : null);
  f.name.focus();
}

function closeGroupEditor() {
  editingGroup = null;
  morphClose($("#group-modal"));
}

async function saveGroupEditor(ev) {
  ev.preventDefault();
  const f = $("#group-form");
  const group = {
    id: editingGroup || "",
    name: f.name.value,
    members: $$("#group-members input:checked").map((c) => c.value),
  };
  try {
    cfg = await invoke("save_group", { group });
    closeGroupEditor();
    renderAll();
    toast("Group saved");
  } catch (e) {
    toast(errText(e), true);
  }
}

async function removeGroupEditing() {
  const g = groupById(editingGroup);
  if (!g) return;
  if (!(await confirmBox("Remove group?", `"${g.name}" will be removed. Its devices stay.`, "Remove"))) return;
  cfg = await invoke("remove_group", { id: g.id });
  closeGroupEditor();
  renderAll();
}

/* ---------------------------------------------------- swipe between tabs
   On a touch screen, a sideways swipe anywhere on Home switches to the next
   (swipe left) or previous (swipe right) tab, with the same animation as
   tapping it. Off in edit mode (the grips need the finger), and not on the
   tab row itself, which scrolls sideways on its own. It counts when the
   finger went clearly sideways: 60 px, or a quick 30 px flick, and at least
   twice as far across as up or down, so scrolling the page never flips a
   tab. Swipes starting at the screen's edge are left to Android's back
   gesture. Past the first or last tab the tiles just nudge. */

function wireTabSwipe() {
  const EDGE = 24, FAR = 60, FLICK = 30, FLICK_MS = 250;
  let start = null;
  const page = $("#page-home");
  page.addEventListener("touchstart", (e) => {
    const t = e.touches[0];
    start = null;
    if (e.touches.length !== 1 || editMode || dragging || !(cfg.rooms || []).length) return;
    if (e.target.closest(".room-tabs")) return;
    if (t.clientX < EDGE || t.clientX > innerWidth - EDGE) return;
    start = { x: t.clientX, y: t.clientY, at: Date.now() };
  }, { passive: true });
  page.addEventListener("touchmove", (e) => { if (e.touches.length !== 1) start = null; }, { passive: true });
  page.addEventListener("touchcancel", () => (start = null), { passive: true });
  page.addEventListener("touchend", (e) => {
    if (!start || editMode) return;
    const t = e.changedTouches[0];
    const dx = t.clientX - start.x, dy = t.clientY - start.y;
    const quick = Date.now() - start.at < FLICK_MS;
    start = null;
    if (Math.abs(dx) < (quick ? FLICK : FAR) || Math.abs(dx) < 2 * Math.abs(dy)) return;
    const tabs = ["", ...(cfg.rooms || []).map((r) => r.id)];
    const i = tabs.indexOf(openRoom()?.id || "") + (dx < 0 ? 1 : -1);
    if (i < 0 || i >= tabs.length) {
      const n = dx < 0 ? -14 : 14;
      anim($("#plug-grid"), [{ transform: "none" }, { transform: `translateX(${n}px)` }, { transform: "none" }],
        { duration: 300, easing: "ease-out" });
      return;
    }
    log("DEBUG", `Swiped to tab ${i + 1} of ${tabs.length}`);
    setHomeTab(tabs[i]);
  }, { passive: true });
}

/* ---------------------------------------------------- room editor
   Opened from the Add sheet (New room) or, in edit mode, by tapping a
   room's tab. Lists groups, then devices; ones already in another room say
   so, and picking them moves them here. */

let editingRoom = null;      // room ID in the room editor, "" = new, null = closed

// `addOnly`: the + square on a room's tab. Lists only what isn't in the
// room yet, without the name; Save adds the picked ones at the end.
let roomAddOnly = false;

function openRoomEditor(rid, addOnly = false) {
  closeAddSheet();
  editingRoom = rid || "";
  roomAddOnly = addOnly && !!rid;
  const r = roomById(rid) || { name: "", members: [] };
  const f = $("#room-form");
  f.name.value = r.name;
  $("#room-name-field").hidden = roomAddOnly;
  $("#room-members-label").textContent = roomAddOnly ? "Pick what to add" : "In this room";
  const where = (id) => (cfg.rooms || []).find((x) => x.id !== r.id && x.members.includes(id));
  const row = (id, name, kind) => {
    const other = where(id);
    return `
    <label class="check member">
      <input type="checkbox" value="${esc(id)}" ${r.members.includes(id) ? "checked" : ""}><span></span>
      <div class="m-name">${esc(name)}</div><small>${kind}${other ? ` · in ${esc(other.name)}` : ""}</small>
    </label>`;
  };
  const offer = (id) => !roomAddOnly || !r.members.includes(id);
  $("#room-members").innerHTML =
    (cfg.groups || []).filter((g) => offer(g.id)).map((g) => row(g.id, g.name, "Group")).join("") +
    cfg.devices.filter((d) => offer(d.id)).map((d) => row(d.id, label(d), status[d.id]?.light ? "Light" : "Device")).join("") ||
    `<p class="muted">Everything is already in this room.</p>`;
  $("#room-title").textContent = roomAddOnly ? `Add to ${r.name}` : rid ? "Edit room" : "New room";
  $("#rm-remove").hidden = !rid || roomAddOnly;
  // Out of the + square ("add to room"), the room's tab, or in place.
  morphOpen($("#room-modal"), roomAddOnly ? "#room-add-tile" : rid ? "#room-tabs .room-tab.active" : null);
  if (!roomAddOnly) f.name.focus();
}

// − on a tile in a room's tab: out of the room, nothing else changes. The
// tile shrinks away first, then the rest close the gap.
async function takeOutOfRoom(id) {
  const r = openRoom();
  if (!r) return;
  const tile = $$("#plug-grid .plug").find((el) => tileId(el) === id);
  const out = anim(tile, [{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.7)" }],
    { duration: 200, easing: "ease-in", fill: "forwards" });
  if (out) await out.finished;
  const what = groupById(id)?.name || label(cfg.devices.find((d) => d.id === id) || { id });
  log("INFO", `Took ${what} out of ${r.name}`);
  try {
    cfg = await invoke("save_room", { room: { ...r, members: r.members.filter((m) => m !== id) } });
  } catch (e) {
    toast(errText(e), true);
  }
  animateTileReorder(() => renderHome());
}

function closeRoomEditor() {
  editingRoom = null;
  morphClose($("#room-modal"));
}

async function saveRoomEditor(ev) {
  ev.preventDefault();
  const f = $("#room-form");
  const old = roomById(editingRoom);
  const picked = $$("#room-members input:checked").map((c) => c.value);
  // Add only: what's there stays, the picked ones come after it.
  if (roomAddOnly) picked.unshift(...(old?.members || []));
  // Keep the room's own order for what stays; newly picked items go at the end.
  const members = [...(old?.members || []).filter((id) => picked.includes(id)), ...picked.filter((id) => !old?.members.includes(id))];
  const room = { id: editingRoom || "", name: f.name.value, members };
  try {
    const before = new Set((cfg.rooms || []).map((r) => r.id));
    cfg = await invoke("save_room", { room });
    closeRoomEditor();
    // A new room opens straight away.
    const made = (cfg.rooms || []).find((r) => !before.has(r.id));
    if (made) setHomeTab(made.id);
    renderAll();
    toast("Room saved");
  } catch (e) {
    toast(errText(e), true);
  }
}

async function removeRoomEditing() {
  const r = roomById(editingRoom);
  if (!r) return;
  if (!(await confirmBox("Remove room?", `"${r.name}" will be removed. Its devices and groups stay on the Home tab.`, "Remove"))) return;
  try {
    cfg = await invoke("remove_room", { id: r.id });
  } catch (e) {
    toast(errText(e), true);
    return;
  }
  closeRoomEditor();
  if (homeTab === r.id) setHomeTab("");
  renderAll();
}

let lastFound = [];          // the last manual scan's results, shown in the Add sheet

// Kasa devices say who they are, so they're added straight from the scan.
// Tuya devices also need a local key, so Add opens the editor instead.
function renderScanResults() {
  const box = $("#scan-results");
  box.hidden = false;
  const newKasa = lastFound.filter((f) => !f.saved && f.protocol === "kasa").length;
  const rows = lastFound.map((f, i) => {
    const tag = f.protocol === "kasa" ? `Kasa${f.model ? " " + f.model : ""}`
      : `Tuya${f.version && f.version !== "auto" ? " v" + f.version : ""}`;
    const who = f.name || f.id ? `<b>${esc(f.name || f.id)}</b>` : `Unknown ${f.protocol === "kasa" ? "Kasa" : "Tuya"} device`;
    const action = f.saved ? `<span class="saved">Saved</span>`
      : `<button class="btn outline" data-add-found="${i}">Add</button>`;
    return `
      <div class="r">
        <span class="ip">${esc(f.ip)}</span>
        <span class="who">${who} <span class="tag">${esc(tag)}</span></span>
        ${action}
      </div>`;
  }).join("");
  box.innerHTML = lastFound.length
    ? (newKasa > 1 ? `<div class="r all"><span class="who">${newKasa} new Kasa devices</span><button class="btn primary" data-add-all>Add all</button></div>` : "") + rows
    : `<div class="r"><span class="who">No devices answered. Make sure this device is on the same Wi-Fi as your smart devices.</span></div>`;
}

// Save one found Kasa device as-is. Returns true when it was added.
async function addKasaFound(f) {
  const device = { protocol: "kasa", id: f.id, name: f.name || "", ip: f.ip, key: "", version: "auto", switch_dp: "" };
  try {
    cfg = await invoke("save_device", { device, originalId: null });
    f.saved = true;
    return true;
  } catch (e) {
    toast(`${f.name || f.ip}: ${errText(e)}`, true);
    return false;
  }
}

async function addFound(i) {
  const f = lastFound[i];
  if (!f || f.saved) return;
  if (f.protocol === "kasa") {
    if (await addKasaFound(f)) {
      toast(`Added ${f.name || f.ip}`);
      renderScanResults();
      renderAll();
      refreshOne(f.id);
    }
    return;
  }
  openEditor("");
  const ed = $("#editor");
  ed.protocol.value = "tuya";
  ed.ip.value = f.ip;
  if (f.id) ed.id.value = f.id;
  showProtocolFields();
}

async function addAllKasa(btn) {
  await withSpinner(btn, async () => {
    const todo = lastFound.filter((f) => !f.saved && f.protocol === "kasa");
    let added = 0;
    for (const f of todo) if (await addKasaFound(f)) added++; // one at a time: each save rewrites the config
    toast(`Added ${added} Kasa device${added === 1 ? "" : "s"}`);
    renderAll();
    refreshAll();
  });
  renderScanResults();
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
      lastFound = r.found;
      renderScanResults();
      const fresh = r.found.filter((f) => !f.saved).length;
      toast(`Found ${r.found.length} device(s)` + (r.updated ? `, updated ${r.updated}` : "") + (fresh ? `, ${fresh} new` : ""));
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

/* ================================================================ export / import
   Export shows a one-time 6-digit code (and the same code as a QR). Import
   takes the code; the two devices then connect directly and the device list
   is sent encrypted (transfer.rs). The text code ("SB1:…") is the fallback
   when they can't reach each other. Importing adds or updates devices by ID
   and never removes any. */

let xferTimer = null;

// Count down from 2:00 in `el`, the transfer's lifetime.
function startCountdown(el) {
  clearInterval(xferTimer);
  let left = 120;
  const tick = () => {
    el.textContent = left > 0 ? `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` : "";
    if (left-- <= 0) clearInterval(xferTimer);
  };
  tick();
  xferTimer = setInterval(tick, 1000);
}

function stopCountdown() {
  clearInterval(xferTimer);
  $("#ex-timer").textContent = "";
  $("#im-timer").textContent = "";
}

function setStatus(el, text, kind = "") {
  el.className = `xfer-status ${kind}`;
  el.innerHTML = (kind === "busy" ? '<span class="spin"></span>' : "") + esc(text);
}

const isCancel = (e) => errText(e) === "Cancelled";

async function openExport() {
  let s;
  try { s = await invoke("export_start"); }
  catch (e) { toast(errText(e), true); return; }
  $("#ex-count").textContent = `${s.count} device${s.count === 1 ? "" : "s"}. On the other device: Settings → Export & import → Import, then scan this QR or type the code.`;
  $("#ex-code").textContent = `${s.code.slice(0, 3)} ${s.code.slice(3)}`;
  $("#ex-qr").innerHTML = s.svg.replace(/^<\?xml[^>]*>\s*/, "");
  $("#ex-close").textContent = "Cancel";
  setStatus($("#ex-status"), "Looking for the other device…", "busy");
  $("#export-modal").hidden = false;
  startCountdown($("#ex-timer"));
  try {
    const where = await invoke("export_send", { code: s.code });
    setStatus($("#ex-status"), `Sent to ${where} ✓`, "ok");
    toast("Devices exported");
  } catch (e) {
    if (isCancel(e)) return;
    setStatus($("#ex-status"), errText(e), "bad");
  } finally {
    stopCountdown();
  }
  $("#ex-close").textContent = "Done";
}

function closeExport() {
  invoke("transfer_cancel").catch(() => {});
  stopCountdown();
  $("#export-modal").hidden = true;
  $("#ex-qr").innerHTML = "";
  $("#ex-code").textContent = "";
}

// Opens the Import dialog. On a Linux PC with a firewall, explains why it
// can't receive and lists the optional (not recommended) firewall commands.
async function openImport(prefill) {
  $("#import-modal").hidden = false;
  let check;
  try { check = await invoke("import_check"); }
  catch { check = { can_listen: true, commands: [] }; }
  $("#im-blocked").hidden = check.can_listen;
  $("#im-form").hidden = !check.can_listen;
  if (!check.can_listen) {
    $("#im-reason").textContent = check.reason;
    $("#im-temp").hidden = !check.can_open_temp;
    $("#im-commands").innerHTML = check.commands.map((c, i) => `
      <div class="fw-cmd">
        <div class="fw-label">${esc(c.label)}</div>
        <div class="fw-row"><code>${esc(c.command)}</code><button class="btn outline" data-copy-cmd="${i}">Copy</button></div>
      </div>`).join("");
    $("#im-commands").dataset.cmds = JSON.stringify(check.commands.map((c) => c.command));
    return;
  }
  const code = $("#im-code");
  code.value = prefill || "";
  code.disabled = false;
  $("#im-start").disabled = false;
  $("#im-scan").hidden = !isMobile();
  $("#im-close").textContent = "Cancel";
  setStatus($("#im-status"), "");
  if (prefill) startImport();
  else code.focus();
}

async function startImport() {
  const code = $("#im-code").value;
  if (code.replace(/\D/g, "").length !== 6) { toast("Enter the 6-digit code shown on the exporting device", true); return; }
  $("#im-code").disabled = true;
  $("#im-start").disabled = true;
  setStatus($("#im-status"), "Waiting for the other device to connect…", "busy");
  startCountdown($("#im-timer"));
  let text = null;
  try {
    text = await invoke("import_receive", { code });
  } catch (e) {
    if (isCancel(e)) return;
    setStatus($("#im-status"), errText(e), "bad");
    $("#im-code").disabled = false;
    $("#im-start").disabled = false;
    return;
  } finally {
    stopCountdown();
    invoke("firewall_close_temp").catch(() => {});
  }
  $("#import-modal").hidden = true;
  await importCode(text);
}

// Linux with a firewall: open the ports for this one import. The password is
// asked once; the backend closes them again when the import ends.
async function openFirewallTemp() {
  await withSpinner($("#im-open"), async () => {
    try {
      await invoke("firewall_open_temp");
      toast("Firewall open for this import");
      await openImport();
    } catch (e) {
      toast(errText(e), true);
    }
  });
}

function closeImport() {
  invoke("transfer_cancel").catch(() => {});
  invoke("firewall_close_temp").catch(() => {});
  stopCountdown();
  $("#import-modal").hidden = true;
}

async function copyTextCode() {
  try {
    const s = await invoke("share_code");
    await copyText(s.code, "Text code copied. It contains your local keys: paste it only on your own devices.");
  } catch (e) {
    toast(errText(e), true);
  }
}

async function importCode(code) {
  code = (code || "").trim();
  if (!code) { toast("Paste a share code first", true); return; }
  let p;
  try { p = await invoke("preview_share", { code }); }
  catch (e) { toast(errText(e), true); return; }
  const groups = (p.groups_added || 0) + (p.groups_updated || 0);
  const rooms = (p.rooms_added || 0) + (p.rooms_updated || 0);
  if (!p.added && !p.updated && !groups && !rooms) { toast("Already up to date: every device in the code is here"); return; }
  const parts = [p.added && `add ${p.added} new device${p.added === 1 ? "" : "s"}`, p.updated && `update ${p.updated}`,
    groups && `bring over ${groups} group${groups === 1 ? "" : "s"}`,
    rooms && `${rooms} room${rooms === 1 ? "" : "s"}`].filter(Boolean);
  if (!(await confirmBox("Import devices?", `This will ${parts.join(" and ")}. No devices are removed.`, "Import"))) return;
  try {
    const r = await invoke("import_share", { code });
    cfg = r.config;
    $("#share-input").value = "";
    renderAll();
    const gr = (r.result.groups_added || 0) + (r.result.groups_updated || 0);
    const rm = (r.result.rooms_added || 0) + (r.result.rooms_updated || 0);
    toast(`Imported: ${r.result.added} new, ${r.result.updated} updated${gr ? `, ${gr} group${gr === 1 ? "" : "s"}` : ""}${rm ? `, ${rm} room${rm === 1 ? "" : "s"}` : ""}`);
    refreshAll();
  } catch (e) {
    toast(errText(e), true);
  }
}

// Scan a QR with the phone camera. An Export QR (SBX1:123456) fills in the
// code and starts the import; an old text-code QR (SB1:…) imports directly.
async function scanQr() {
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
  if (!content) return;
  if (content.startsWith("SBX1:")) {
    $("#im-code").value = content.slice(5);
    startImport();
  } else if (content.startsWith("SB1:")) {
    closeImport();
    await importCode(content);
  } else {
    toast("That QR code isn't from TheTimeVortex SmartHome", true);
  }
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
  $("#set-scan-interval").value = String(s.auto_scan_interval ?? 0);
  $("#set-verbose").checked = !!s.verbose_logging; // Debug → Console
  $("#set-scanfail").checked = !!s.scan_on_failure;
  $("#set-prerelease").checked = !!s.update_prerelease;
  // Tray options: Windows and Linux only. Start minimized only applies to a
  // launch at login, and both it and close-to-tray need a tray icon.
  const desktop = ["windows", "linux"].includes(info.platform);
  $("#desktop-checks").hidden = !desktop;
  $("#tray-hint").hidden = !desktop || info.tray !== false;
  $("#set-autostart").checked = !!s.start_with_system;
  $("#set-minimized").checked = !!s.start_minimized;
  $("#set-minimized").disabled = !s.start_with_system || info.tray === false;
  $("#set-closetray").checked = !!s.close_to_tray;
  $("#set-closetray").disabled = info.tray === false;
  // Shown on the collapsed card headers.
  $("#theme-name").textContent = (THEMES.find(([id]) => id === s.theme) || THEMES[0])[1];
  const every = $("#set-scan-interval").selectedOptions[0]?.textContent || "";
  $("#scan-summary").textContent = Number(s.auto_scan_interval) > 0 ? `Every ${every}` : "Off";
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

const logText = (lines) => lines.map((l) => `${l.time} ${l.level.padEnd(7)} ${l.message}`).join("\n");

async function copyLog() {
  await copyText(logText(await invoke("get_logs", { shared: true })), "Log copied");
}

// Writes the log to a text file in Downloads (the backend picks the folder).
async function saveLog() {
  try {
    const path = await invoke("save_log");
    toast(`Log saved to ${path}`);
  } catch (e) {
    toast(`${errText(e)}. Use Copy all instead.`, true);
  }
  renderConsole(true);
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
  // Debug features go away with the tab.
  if (cfg.settings.verbose_logging) saveSettings({ verbose_logging: false });
  showPage("about");
  toast("Debug tab hidden. Tap the icon 7 times to bring it back.");
}

/* Verbose logging, the UI's part: only what the webview itself knows.
   Hardware and OS come from the system in Rust (system.rs), never from here:
   web engines hide or fake them against fingerprinting (WebKitGTK calls
   every GPU "Apple GPU", and its user agent always says X11). The backend
   drops VERBOSE lines while verbose is off, and masks names in every line. */
function logClientInfo() {
  if (!cfg.settings.verbose_logging) return;
  const v = (m) => log("VERBOSE", m);
  v(`Window ${innerWidth}×${innerHeight} at ${devicePixelRatio}x scale`);
  v(`Language ${navigator.language}, time zone ${Intl.DateTimeFormat().resolvedOptions().timeZone}`);
  v(`Reduced motion: ${reduceMotion() ? "on" : "off"}`);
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
// Meant to be sent privately: local IPs are kept, but names, IDs and the
// home folder are masked by the backend (mask_text, as in the log), and local
// keys and the cloud Access ID are left out.
async function copyDebugReport() {
  const lines = await invoke("get_logs", { shared: true });
  const app = Object.entries(debugApp()).map(([k, v]) => `${k}: ${v}`).join("\n");
  const st = cfg.devices.map((d) => ({ name: label(d), ...(status[d.id] || { id: d.id }) }));
  const conf = configForDebug(false);
  if (conf.settings?.cloud_access_id) conf.settings.cloud_access_id = "(hidden)";
  const report = [
    "## TheTimeVortex SmartHome debug report", app,
    "## Device status", JSON.stringify(st, null, 2),
    "## Config (local keys hidden)", JSON.stringify(conf, null, 2),
    "## Log", logText(lines),
  ].join("\n\n");
  await copyText(await invoke("mask_text", { text: report }), "Debug report copied");
}

/* ================================================================ about */

/* ================================================================ updates
   Settings → "Pre-release updates" picks the channel (off = releases only,
   on = pre-releases only). About has one button for it all, and no version
   picker (old versions can be buggy). It only ever targets the newest
   version of the channel:
                        desktop             Android
     newest > running   Update              Update
     newest = running   Check for updates   Check for updates
     newest < running   Downgrade           Check for updates
   newest < running means the running build isn't in the channel (a dev
   build, or the other channel). Android refuses to downgrade without an
   uninstall. There's no reinstall: like most apps, being on the latest
   version just means there's nothing to do.
   Nothing installs on its own; the user always presses Install. */

let updInfo = null;         // last check_updates result
let installing = false;

const PLATFORM_NAMES = { linux: "Linux", windows: "Windows", android: "Android", macos: "macOS" };
const platformName = () => PLATFORM_NAMES[info.platform] || info.platform || "this platform";
// The release the button would install, or null when there's nothing to do
// (see the table above).
function installTarget() {
  const u = updInfo;
  if (!u?.releases.length) return null;
  if (u.newer) return u.releases[0];
  return u.ahead && info.platform !== "android" ? u.releases[0] : null;
}

// Why the target can't be installed here ("" if it can).
function installBlocked(r) {
  if (!r) return "";
  if (!updInfo.can_install) return updInfo.install_note;
  if (!r.asset_url) return `${r.version} has no download for ${platformName()}.`;
  return "";
}

// `prompt`: on launch, show the update dialog (promptUpdate) instead of the
// "is available" toast when there's an update that can be installed here.
async function checkUpdates(quiet, prompt = false) {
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
    renderUpdateButton();
    // On launch, a skipped version gets neither the dialog nor the toast.
    if (u.newer && !(prompt && (promptUpdate() || u.newest === cfg.settings.update_skipped))) toast(`TheTimeVortex SmartHome ${u.newest} is available. See About.`);
    else if (!quiet) {
      toast(!u.releases.length ? `No ${channel} published yet`
        : u.ahead ? `You're on a newer version than all ${channel}` : "You're on the latest version");
    }
  } catch (e) {
    if (!quiet) toast(errText(e), true);
  }
}

/* ---------------------------------------------------- release notes
   GitHub release notes are Markdown. This renders the common parts
   (headings, lists, bold, `code`, code blocks, links, rules). Everything is
   escaped first, so text in a release can never become HTML; links only
   open http(s) addresses, in the browser. */

function inlineMd(text) {
  // Split out `code` first so nothing inside it is touched.
  return text.split(/(`[^`]+`)/).map((part) => {
    if (/^`[^`]+`$/.test(part)) return `<code>${esc(part.slice(1, -1))}</code>`;
    let h = esc(part);
    h = h.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, (_, t, u) => `<a href="#" data-url="${u}">${t}</a>`);
    h = h.replace(/(^|[\s(])(https?:\/\/[^\s<)]+)/g, (_, pre, u) => `${pre}<a href="#" data-url="${u}">${u}</a>`);
    h = h.replace(/\*\*(.+?)\*\*/g, "<b>$1</b>");
    return h;
  }).join("");
}

function renderNotes(md) {
  const out = [];
  let para = [], list = null, code = null;
  const flushPara = () => { if (para.length) out.push(`<p>${inlineMd(para.join(" "))}</p>`); para = []; };
  const flushList = () => { if (list) out.push(`<ul>${list.map((li) => `<li>${inlineMd(li)}</li>`).join("")}</ul>`); list = null; };
  for (const line of md.replace(/\r\n?/g, "\n").split("\n")) {
    if (code) {
      if (/^\s*```/.test(line)) { out.push(`<pre><code>${esc(code.join("\n"))}</code></pre>`); code = null; }
      else code.push(line);
      continue;
    }
    let m;
    if (/^\s*```/.test(line)) { flushPara(); flushList(); code = []; }
    else if (!line.trim()) { flushPara(); flushList(); }
    else if ((m = line.match(/^\s*(#{1,6})\s+(.*)$/))) {
      flushPara(); flushList();
      const tag = m[1].length <= 2 ? "h4" : "h5";
      out.push(`<${tag}>${inlineMd(m[2].replace(/\s*#+\s*$/, ""))}</${tag}>`);
    }
    else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) { flushPara(); flushList(); out.push("<hr>"); }
    else if ((m = line.match(/^\s*[-*+]\s+(.*)$/))) { flushPara(); (list ||= []).push(m[1]); }
    else if (list && /^\s+\S/.test(line)) list[list.length - 1] += " " + line.trim(); // wrapped list item
    else { flushList(); para.push(line.trim()); }
  }
  if (code) out.push(`<pre><code>${esc(code.join("\n"))}</code></pre>`);
  flushPara(); flushList();
  return out.join("");
}

// Shows the notes of what Install would install, else of the running
// version, else of the newest. Checks for updates first if that hasn't
// happened yet, so there is something to show.
async function openReleaseNotes() {
  if (!updInfo) await withSpinner($("#btn-releases"), () => checkUpdates(true));
  const r = installTarget() || updInfo?.releases.find((x) => x.relation === "same") || updInfo?.releases[0];
  if (!r) { toast(updInfo ? "No releases to show notes for" : "Couldn't load the release notes", !updInfo); return; }
  $("#notes-title").textContent = r.name && r.name !== r.version ? `${r.name}` : `Version ${r.version}`;
  const date = r.date ? new Date(r.date).toLocaleDateString([], { year: "numeric", month: "long", day: "numeric" }) : "";
  $("#notes-meta").textContent = [`v${r.version}`, date, r.relation === "same" ? "installed" : ""].filter(Boolean).join(" · ");
  $("#notes-body").innerHTML = r.body ? renderNotes(r.body) : `<p class="notes-empty">This release has no notes.</p>`;
  $("#notes-body").scrollTop = 0;
  $("#notes-github").hidden = !r.url;
  $("#notes-github").onclick = () => openUrl(r.url);
  // Grows out of the Release notes button, and shrinks back into it.
  morphOpen($("#notes-modal"), "#btn-releases");
}

const closeReleaseNotes = () => morphClose($("#notes-modal"));

/* ---------------------------------------------------- update dialog
   On launch only. Shows the new version's notes with Skip and Update.
   Only for a real update (not a downgrade) that can be installed here.
   Skip remembers that version (settings.update_skipped), so later launches
   don't ask about it again; the next newer version does. Update counts as
   the confirmation, so installUpdate doesn't ask a second time. */

// Returns true if the dialog was shown.
function promptUpdate() {
  const r = installTarget();
  if (!r || r.relation !== "newer" || installBlocked(r)) return false;
  if (r.version === cfg.settings.update_skipped) {
    log("INFO", `Update dialog: not shown, ${r.version} was skipped`);
    return false;
  }
  fillUpdateDialog(r);
  log("INFO", `Update dialog: ${r.version} is available (running ${info.version})`);
  morphOpen($("#update-modal"), null);
  return true;
}

function fillUpdateDialog(r) {
  const date = r.date ? new Date(r.date).toLocaleDateString([], { year: "numeric", month: "long", day: "numeric" }) : "";
  $("#upd-modal-title").textContent = `Update to ${r.version}?`;
  $("#upd-modal-meta").textContent = [r.name && r.name !== r.version ? r.name : "", date, `you have v${info.version}`].filter(Boolean).join(" · ");
  $("#upd-modal-body").innerHTML = r.body ? renderNotes(r.body) : `<p class="notes-empty">This release has no notes.</p>`;
  $("#upd-modal-body").scrollTop = 0;
  $("#upd-modal-after").textContent = `Downloads ${r.asset_name} from GitHub. ` + (info.platform === "android"
    ? "Android will ask you to confirm the install."
    : "The app restarts when it's done.");
}

function closeUpdatePrompt(update) {
  const r = installTarget();
  log("INFO", `Update dialog: ${update ? "Update" : "Skip"}${r ? ` (${r.version})` : ""}`);
  morphClose($("#update-modal"));
  if (!update) {
    if (r) saveSettings({ update_skipped: r.version });
    return;
  }
  showPage("about"); // the download progress is shown there
  installUpdate(true);
}

// "Update" / "Downgrade" when there's something installable, otherwise
// "Check for updates". If the update can't be installed here (e.g. not
// running from an AppImage) the button stays on "Check" and the note says why.
function renderUpdateButton() {
  if (installing) return; // the button is showing a spinner
  const r = installTarget();
  const why = installBlocked(r);
  const b = $("#btn-updates");
  const mode = !r || why ? "check" : r.relation === "older" ? "downgrade" : "update";
  b.textContent = { check: "Check for updates", update: "Update", downgrade: "Downgrade" }[mode];
  b.classList.toggle("primary", mode !== "check");
  b.classList.toggle("secondary", mode === "check");
  b.dataset.mode = mode;
  $("#upd-note").textContent = why;
  $("#upd-note").hidden = !why;
}

// Checks with a spinner on the button, then puts the right label back
// (withSpinner restores the label it started with).
async function checkWithSpinner(quiet = false) {
  await withSpinner($("#btn-updates"), () => checkUpdates(quiet));
  renderUpdateButton();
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

// `confirmed`: already confirmed in the update dialog, don't ask again.
async function installUpdate(confirmed = false) {
  const r = installTarget();
  if (!r || installing || installBlocked(r)) return;
  const verb = r.relation === "older" ? "Downgrade to" : "Update to";
  const after = info.platform === "android"
    ? "Android will ask you to confirm the install."
    : "The app restarts when it's done.";
  if (!confirmed && !(await confirmBox(`${verb} ${r.version}?`, `Downloads ${r.asset_name} from GitHub. ${after}`, verb.split(" ")[0]))) return;

  installing = true;
  const btn = $("#btn-updates");
  btn.disabled = true;
  btn.innerHTML = `<span class="spin"></span>Installing`;
  $("#set-prerelease").disabled = true;
  showProgress(0, 0);
  try {
    // Desktop: the app restarts and this never returns. Android: returns
    // once the system installer is open.
    toast(await invoke("install_update", { version: r.version, prerelease: updInfo.prerelease }));
  } catch (e) {
    toast(errText(e), true);
  } finally {
    installing = false;
    btn.disabled = false;
    $("#set-prerelease").disabled = false;
    $("#upd-progress").hidden = true;
    renderUpdateButton();
  }
}

function renderAbout() {
  $("#ver").textContent = `v${info.version}`;
  const pill = $("#update-pill");
  if (!pill.classList.contains("ok") && !pill.classList.contains("warn")) pill.lastElementChild.textContent = `v${info.version}`;
  $("#about-platform").textContent = info.platform ? platformName() : "—";
  $("#im-scan").hidden = !isMobile();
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

/* ================================================================ dropdowns
   Every <select> in a .select-wrap gets a themed dropdown instead of the
   system one. The real <select> stays in the page, invisible, and is still
   the source of truth: the rest of the app keeps reading and setting
   .value, filling it with innerHTML and listening for "change", unchanged.

   - The button shows the selected option's text. It's kept in step with
     the select by wrapping that one select's value/selectedIndex setters,
     and by a MutationObserver for new options and `disabled`.
   - Picking an option selects it in the real select and fires
     "input" and "change" on it, like the system dropdown would.
   - The menu is built fresh from the select's options each time it opens,
     so lists filled later (protocols, versions) are always current.
   - It's added to <body> with position: fixed, so a scrolling sheet can't
     clip it. It opens below the button, or above if there's more room
     there, and unfolds from the button's edge (clip-path).
   - The select stays focusable for form validation (the editor's required
     Protocol), but is out of the tab order: the button takes its place.
   - Keys: ↓/↑ open it and move, Enter/Space pick, Esc/Tab close. Tapping
     outside, scrolling the page or resizing closes it. */

const SEL_VALUE = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value");
const SEL_INDEX = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "selectedIndex");
const DD_EASE = "cubic-bezier(.2,.9,.25,1)";
let openDropdown = null; // { sel, close } of the menu that's open

function enhanceSelect(sel) {
  const wrap = sel.parentElement;
  wrap.classList.add("dd");
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "input dd-btn";
  btn.setAttribute("aria-haspopup", "listbox");
  btn.setAttribute("aria-expanded", "false");
  const label = sel.closest(".field")?.querySelector("label")?.textContent;
  if (label) btn.setAttribute("aria-label", label);
  wrap.prepend(btn);
  sel.tabIndex = -1;
  sel.setAttribute("aria-hidden", "true");

  const sync = () => {
    const o = sel.selectedOptions[0];
    btn.textContent = o ? o.textContent : "";
    btn.classList.toggle("placeholder", !o || o.disabled); // e.g. "Choose…"
    btn.disabled = sel.disabled;
  };
  for (const [prop, d] of [["value", SEL_VALUE], ["selectedIndex", SEL_INDEX]]) {
    Object.defineProperty(sel, prop, {
      configurable: true,
      get() { return d.get.call(this); },
      set(v) { d.set.call(this, v); sync(); },
    });
  }
  new MutationObserver(sync).observe(sel, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["disabled"] });
  sel.addEventListener("change", sync);
  sel._ddSync = sync;

  btn.addEventListener("click", () => openDropdownMenu(sel, btn));
  btn.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    if (openDropdown?.sel !== sel) openDropdownMenu(sel, btn);
  });
  sync();
}

function openDropdownMenu(sel, btn) {
  if (openDropdown) {
    const same = openDropdown.sel === sel;
    openDropdown.close(false);
    if (same) return; // a second tap on the button closes it
  }
  const opts = [...sel.options].filter((o) => !o.disabled && !o.hidden);
  if (!opts.length || sel.disabled) return;
  const wrap = sel.parentElement;
  const motion = !reduceMotion();

  const menu = document.createElement("div");
  menu.className = "dd-menu";
  menu.setAttribute("role", "listbox");
  menu.innerHTML = opts.map((o, i) =>
    `<div class="dd-opt${o.selected ? " sel" : ""}" role="option" aria-selected="${o.selected}" data-i="${i}">${esc(o.textContent)}</div>`).join("");
  document.body.append(menu);

  // Below the button, or above when that has more room. Never off screen.
  const r = btn.getBoundingClientRect();
  menu.style.minWidth = `${r.width}px`;
  const below = innerHeight - r.bottom - 12, above = r.top - 12;
  const up = menu.offsetHeight > below && above > below;
  menu.style.maxHeight = `${Math.min(320, up ? above : below)}px`;
  menu.style.top = up ? `${r.top - 6 - menu.offsetHeight}px` : `${r.bottom + 6}px`;
  menu.style.left = `${Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.transformOrigin = up ? "50% 100%" : "50% 0";

  const items = [...menu.children];
  let active = Math.max(0, opts.findIndex((o) => o.selected));
  const setActive = (i, scroll = true) => {
    active = (i + items.length) % items.length;
    items.forEach((el, k) => el.classList.toggle("active", k === active));
    if (scroll) items[active].scrollIntoView({ block: "nearest" });
  };
  setActive(active);

  wrap.classList.add("open");
  btn.setAttribute("aria-expanded", "true");
  if (motion) {
    menu.animate([
      { opacity: 0, transform: `translateY(${up ? 6 : -6}px) scale(.96)`, clipPath: up ? "inset(100% 0 0 0 round 16px)" : "inset(0 0 100% 0 round 16px)" },
      { opacity: 1, transform: "none", clipPath: "inset(0 0 0 0 round 16px)" },
    ], { duration: 240, easing: DD_EASE });
  }

  let closed = false;
  const close = (focus = true) => {
    if (closed) return;
    closed = true;
    openDropdown = null;
    wrap.classList.remove("open");
    btn.setAttribute("aria-expanded", "false");
    document.removeEventListener("pointerdown", onDown, true);
    document.removeEventListener("keydown", onKey, true);
    window.removeEventListener("scroll", onScroll, true);
    window.removeEventListener("resize", onResize);
    if (focus) btn.focus({ preventScroll: true });
    if (!motion) { menu.remove(); return; }
    menu.style.pointerEvents = "none";
    menu.animate([
      { opacity: 1, transform: "none" },
      { opacity: 0, transform: `translateY(${up ? 4 : -4}px) scale(.98)` },
    ], { duration: 130, easing: "ease-in", fill: "forwards" }).onfinish = () => menu.remove();
  };
  const pick = (i) => {
    const o = opts[i];
    close();
    if (o.selected) return;
    o.selected = true;
    sel._ddSync();
    sel.dispatchEvent(new Event("input", { bubbles: true }));
    sel.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const onDown = (e) => { if (!menu.contains(e.target) && !btn.contains(e.target)) close(false); };
  const onScroll = (e) => { if (!menu.contains(e.target)) close(false); };
  const onResize = () => close(false);
  const onKey = (e) => {
    const k = e.key;
    if (k === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
    else if (k === "Tab") close(false);
    else if (k === "ArrowDown") { e.preventDefault(); setActive(active + 1); }
    else if (k === "ArrowUp") { e.preventDefault(); setActive(active - 1); }
    else if (k === "Home") { e.preventDefault(); setActive(0); }
    else if (k === "End") { e.preventDefault(); setActive(items.length - 1); }
    else if (k === "Enter" || k === " ") { e.preventDefault(); pick(active); }
  };
  menu.addEventListener("click", (e) => {
    const el = e.target.closest(".dd-opt");
    if (el) pick(Number(el.dataset.i));
  });
  menu.addEventListener("pointermove", (e) => {
    const el = e.target.closest(".dd-opt");
    if (el && Number(el.dataset.i) !== active) setActive(Number(el.dataset.i), false);
  });
  document.addEventListener("pointerdown", onDown, true);
  document.addEventListener("keydown", onKey, true);
  window.addEventListener("scroll", onScroll, true);
  window.addEventListener("resize", onResize);
  openDropdown = { sel, close };
}

function wire() {
  $$(".select-wrap select").forEach(enhanceSelect);
  $("#tabs").addEventListener("click", (e) => {
    const b = e.target.closest("[data-page]");
    if (b) showPage(b.dataset.page);
  });
  // Keep the nav pill on its tab whenever the tabs change size: first
  // layout (this also places it at start-up), window resizes, switching
  // between sidebar and bottom bar, the Debug tab appearing or hiding.
  const navObserver = new ResizeObserver(() => moveNavIndicator(false));
  navObserver.observe($("#tabs"));
  $$(".tabs .nav-item").forEach((b) => navObserver.observe(b));
  // No browser right-click menu (Reload, Inspect…) in the app. Text fields
  // keep theirs so Cut/Copy/Paste still work. Demo mode in a browser is left alone.
  if (TAURI) document.addEventListener("contextmenu", (e) => {
    if (!e.target.closest("input, textarea, [contenteditable]")) e.preventDefault();
  });
  // Backstop for the img/svg rule in style.css: webviews that ignore
  // -webkit-user-drag still fire dragstart, so cancel it for images.
  document.addEventListener("dragstart", (e) => {
    if (e.target.closest?.("img, svg")) e.preventDefault();
  });
  // Same for the browser's reload / devtools / view-source / zoom shortcuts.
  // Capture phase so nothing on the page sees them first.
  if (TAURI) document.addEventListener("keydown", (e) => {
    const k = e.key.toLowerCase();
    const mod = e.ctrlKey || e.metaKey;
    const blocked =
      k === "f5" || k === "f12" ||
      (mod && k === "r") ||                                      // reload (+Shift: hard reload)
      (mod && e.shiftKey && ["i", "j", "c"].includes(k)) ||      // inspector / console / pick element
      (e.metaKey && e.altKey && ["i", "j", "c"].includes(k)) ||  // same on macOS
      (mod && k === "u") ||                                      // view source
      (mod && ["+", "=", "-", "_", "0"].includes(k));            // zoom in / out / reset
    if (blocked) { e.preventDefault(); e.stopPropagation(); }
  }, true);
  // Ctrl+scroll zoom (also what a touchpad pinch sends on desktop). Must be
  // passive: false, or the browser ignores preventDefault on wheel events.
  if (TAURI) document.addEventListener("wheel", (e) => {
    if (e.ctrlKey || e.metaKey) e.preventDefault();
  }, { passive: false, capture: true });
  document.addEventListener("click", (e) => {
    const go = e.target.closest("[data-goto]");
    if (go) showPage(go.dataset.goto, go); // expands out of the button
    const link = e.target.closest("[data-url]");
    if (link) { e.preventDefault(); openUrl(link.dataset.url); }
  });

  // Home: normal mode switches devices; edit mode reorders or opens the editor.
  wireTileDrag();
  $("#plug-grid").addEventListener("click", async (e) => {
    if (editMode) {
      const un = e.target.closest("[data-unroom]");
      if (un) return takeOutOfRoom(un.dataset.unroom);
      if (e.target.closest("#room-add-tile")) return openRoomEditor(openRoom()?.id, true);
      if (e.target.closest(".drag-handle")) return; // dragging, not editing
      const gt = e.target.closest("[data-group]");
      if (gt) return openGroupEditor(gt.dataset.group);
      const tile = e.target.closest("[data-tile]");
      if (tile) openEditor(tile.dataset.tile);
      return;
    }
    const gp = e.target.closest("[data-group-power]");
    if (gp) {
      if (!gp.disabled) setGroupPower(gp.dataset.groupPower);
      return;
    }
    const gt = e.target.closest("[data-group]");
    if (gt) return openGroupLight(gt.dataset.group);
    const b = e.target.closest(".power");
    if (b) {
      if (!b.disabled) setPower(b.dataset.id, !(status[b.dataset.id]?.on === true));
      return;
    }
    // Anywhere else on a light's tile opens its light panel.
    const tile = e.target.closest("[data-tile]");
    if (tile && status[tile.dataset.tile]?.light) openLight(tile.dataset.tile);
  });
  $("#btn-edit").onclick = () => setEditMode(!editMode);
  wireTabSwipe();
  // Room tabs: switch tab; in edit mode a room's tab opens its editor.
  $("#room-tabs").addEventListener("click", (e) => {
    const b = e.target.closest("[data-tab]");
    if (!b) return;
    // Edit mode: the open room's tab, tapped again, opens its editor.
    if (editMode && b.dataset.room && b.dataset.room === openRoom()?.id) return openRoomEditor(b.dataset.room);
    setHomeTab(b.dataset.tab);
  });
  $("#btn-refresh").onclick = (e) => spinWhile(e.currentTarget, refreshAll);
  $("#btn-add-sheet").onclick = openAddSheet;
  $("#btn-empty-add").onclick = openAddSheet;
  $("#btn-all-on").onclick = () => setAll(true);
  $("#btn-all-off").onclick = () => setAll(false);

  wireLightPanel();

  // Add devices sheet and editor
  $("#add-close").onclick = closeAddSheet;
  $("#add-modal").addEventListener("click", (e) => { if (e.target.id === "add-modal" && !scanning) closeAddSheet(true); });
  $("#btn-add").onclick = () => openEditor("");
  $("#ed-cancel").onclick = closeEditor;
  $("#editor").protocol.onchange = showProtocolFields;
  $("#btn-kasa-lookup").onclick = kasaLookup;
  $("#ed-remove").onclick = removeEditing;
  $("#btn-new-group").onclick = () => openGroupEditor("");
  $("#btn-new-room").onclick = () => openRoomEditor("");
  $("#rm-cancel").onclick = closeRoomEditor;
  $("#rm-remove").onclick = removeRoomEditing;
  $("#room-form").addEventListener("submit", saveRoomEditor);
  $("#gr-cancel").onclick = closeGroupEditor;
  $("#gr-remove").onclick = removeGroupEditing;
  $("#group-form").addEventListener("submit", saveGroupEditor);
  $("#editor").addEventListener("submit", saveEditor);
  $("#key-eye").onclick = () => {
    const k = $("#editor").key;
    k.type = k.type === "password" ? "text" : "password";
  };
  $("#btn-scan").onclick = scanNetwork;
  $("#btn-xfer-export").onclick = openExport;
  $("#ex-close").onclick = closeExport;
  $("#btn-xfer-import").onclick = () => openImport();
  $("#im-start").onclick = startImport;
  $("#im-code").addEventListener("keydown", (e) => { if (e.key === "Enter") startImport(); });
  $("#im-close").onclick = closeImport;
  $("#im-close-blocked").onclick = closeImport;
  $("#im-recheck").onclick = () => openImport();
  $("#im-open").onclick = openFirewallTemp;
  $("#im-scan").onclick = scanQr;
  $("#im-commands").addEventListener("click", (e) => {
    const b = e.target.closest("[data-copy-cmd]");
    if (b) copyText(JSON.parse($("#im-commands").dataset.cmds)[Number(b.dataset.copyCmd)], "Command copied");
  });
  $("#btn-copy-text").onclick = copyTextCode;
  $("#scan-cancel").onclick = () => invoke("plugin:barcode-scanner|cancel").catch(() => {});
  $("#btn-paste-import").onclick = () => importCode($("#share-input").value);
  $("#share-input").addEventListener("keydown", (e) => { if (e.key === "Enter") importCode(e.target.value); });
  $("#btn-import").onclick = importCloud;
  $("#scan-results").addEventListener("click", (e) => {
    const one = e.target.closest("[data-add-found]");
    if (one) return addFound(Number(one.dataset.addFound));
    const all = e.target.closest("[data-add-all]");
    if (all) addAllKasa(all);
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
  // Every collapsible (Settings and Debug cards, the "How do I…" helps)
  // slides open and shut instead of jumping.
  $$("details.card, details.help").forEach(animateDetails);
  $("#theme-grid").addEventListener("click", (e) => {
    const s = e.target.closest("[data-pick]");
    if (s) saveSettings({ theme: s.dataset.pick });
  });
  $("#set-refresh").onchange = (e) => saveSettings({ refresh_interval: Number(e.target.value) });
  $("#set-launch").onchange = (e) => saveSettings({ refresh_on_launch: e.target.checked });
  $("#set-confirm").onchange = (e) => saveSettings({ confirm_all_off: e.target.checked });
  $("#set-scan-interval").onchange = (e) => saveSettings({ auto_scan_interval: Number(e.target.value) });
  $("#set-scanfail").onchange = (e) => saveSettings({ scan_on_failure: e.target.checked });
  $("#set-autostart").onchange = (e) => saveSettings({ start_with_system: e.target.checked });
  $("#set-minimized").onchange = (e) => saveSettings({ start_minimized: e.target.checked });
  $("#set-closetray").onchange = (e) => saveSettings({ close_to_tray: e.target.checked });

  // Debug
  $("#about-icon").addEventListener("click", unlockTap);
  $("#btn-clear-log").onclick = async () => { await invoke("clear_logs"); renderConsole(true); };
  $("#btn-copy-log").onclick = copyLog;
  $("#btn-save-log").onclick = (e) => withSpinner(e.currentTarget, saveLog);
  $("#dbg-keys").onchange = renderDebug;
  $("#set-verbose").onchange = async (e) => {
    await saveSettings({ verbose_logging: e.target.checked });
    logClientInfo(); // only logs if it's now on
    renderConsole(true);
  };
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
  $("#btn-releases").onclick = openReleaseNotes;
  $("#notes-close").onclick = closeReleaseNotes;
  $("#notes-modal").addEventListener("click", (e) => { if (e.target.id === "notes-modal") closeReleaseNotes(); });
  $("#upd-modal-skip").onclick = () => closeUpdatePrompt(false);
  $("#upd-modal-update").onclick = () => closeUpdatePrompt(true);
  $("#update-modal").addEventListener("click", (e) => { if (e.target.id === "update-modal") closeUpdatePrompt(false); });
  $("#btn-updates").onclick = (e) => (e.currentTarget.dataset.mode === "check" ? checkWithSpinner() : installUpdate());
  $("#set-prerelease").onchange = async (e) => {
    await saveSettings({ update_prerelease: e.target.checked });
    updInfo = null; // the result belongs to the other channel now
    renderUpdateButton();
    await checkWithSpinner();
  };
  // Tray menu → "Check for updates": the window is already shown by then.
  if (TAURI?.event) TAURI.event.listen("tray-check-updates", () => {
    log("DEBUG", "Tray asked for an update check");
    showPage("about");
    checkWithSpinner();
  });
  if (TAURI?.event) TAURI.event.listen("update-progress", (e) => { if (installing) showProgress(e.payload.done, e.payload.total); });

  // Refresh when the app comes back to the foreground (if auto refresh is due).
  document.addEventListener("visibilitychange", () => {
    const secs = Number(cfg.settings.refresh_interval) || 0;
    if (!document.hidden && secs && lastRefresh && Date.now() - lastRefresh > secs * 1000) refreshAll();
    // Timers don't run while the app is in the background (Android), so catch up on a missed scan.
    const mins = Number(cfg.settings.auto_scan_interval) || 0;
    if (!document.hidden && mins && Date.now() - Math.max(lastScan, launchedAt) > mins * 60 * 1000) autoScan();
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
  renderUpdateButton();
  if (cfg.settings.refresh_on_launch) refreshAll();
  checkUpdates(true, true); // always on launch (quiet unless there is one, then the update dialog)
  // Verbose belongs to the Debug tab: off if the tab isn't unlocked here.
  if (cfg.settings.verbose_logging && !debugUnlocked()) saveSettings({ verbose_logging: false });
  else logClientInfo();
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
        { id: "8012A1B2C3D4E5F60718293A4B5C6D7E8F901A2B", name: "Desk Light", protocol: "kasa", key: "", ip: "10.0.0.71", version: "auto", switch_dp: "" },
        { id: "8012B3C4D5E6F708192A3B4C5D6E7F8091A2B3C4", name: "Bed Light", protocol: "kasa", key: "", ip: "10.0.0.72", version: "auto", switch_dp: "" },
      ],
      groups: [
        { id: "g1a2b3c4d", name: "Bedroom", members: ["8012A1B2C3D4E5F60718293A4B5C6D7E8F901A2B", "8012B3C4D5E6F708192A3B4C5D6E7F8091A2B3C4"] },
      ],
      rooms: [],
      settings: { theme: "amethyst", refresh_interval: 30, refresh_on_launch: true, confirm_all_off: true, start_with_system: false, start_minimized: false, close_to_tray: false, update_prerelease: false, update_skipped: "", auto_scan_interval: 0, scan_on_failure: true, cloud_region: "us", cloud_access_id: "", verbose_logging: false },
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
  // Like Config::tidy_rooms: drop members whose device or group is gone.
  const demoTidyRooms = () => {
    const known = (m) => D.cfg.devices.some((d) => d.id === m) || D.cfg.groups.some((g) => g.id === m);
    D.cfg.rooms.forEach((r) => (r.members = r.members.filter(known)));
  };
  const st = (id) => {
    const d = D.cfg.devices.find((x) => x.id === id);
    if (d?.protocol === "kasa") {
      D.shade ??= {};
      D.shade[id] ??= { brightness: 70, hue: 0, saturation: 0, color_temp: 2700 };
      return { id, online: true, on: !!D.on[id], model: "KL125(US)", kind: "bulb",
        light: { shade: { ...D.shade[id] }, dimmable: true, color: true, temp: true, temp_min: 2500, temp_max: 6500,
          presets: [{ hue: 0, saturation: 0, color_temp: 2700, brightness: 50 }, { hue: 0, saturation: 100, color_temp: 0, brightness: 100 },
            { hue: 120, saturation: 100, color_temp: 0, brightness: 100 }, { hue: 240, saturation: 100, color_temp: 0, brightness: 100 }],
          circadian: !!D.auto?.[id] } };
    }
    if (d && !d.protocol) return { id, online: false, error: "Choose this device's protocol: ✎ on Home, then tap the device." };
    if (!d || !d.ip || !d.key) return { id, online: false, error: "No IP address yet. Use ＋ → Scan network on Home." };
    const on = !!D.on[id];
    return { id, online: true, on, switch_dp: "1", version: d.version === "auto" ? "3.3" : d.version, power: id.startsWith("eb9") && on ? 1480.5 : null };
  };
  switch (cmd) {
    case "get_config": return Promise.resolve(clone(D.cfg));
    case "app_info": return Promise.resolve({ version: "0.1.0", repo: "TheDoctorTTV/thetimevortex-smarthome", config_dir: "~/.config/com.thetimevortex.smarthome", platform: "linux", tray: true });
    case "save_settings": D.cfg.settings = args.settings; return Promise.resolve(clone(D.cfg));
    case "device_status": return wait(500).then(() => st(args.id));
    case "set_power": D.on[args.id] = args.on; return wait(400).then(() => st(args.id));
    case "set_light": {
      st(args.id); // makes sure the demo shade exists
      const sh = D.shade[args.id], c = args.change;
      D.on[args.id] = true;
      D.auto ??= {};
      if (c.circadian != null) {
        // Like the bulb: Auto picks its own setting (warm and dim here).
        D.auto[args.id] = c.circadian;
        if (c.circadian) Object.assign(sh, { color_temp: 2700, brightness: 5, hue: 0, saturation: 0 });
        return wait(300).then(() => st(args.id));
      }
      D.auto[args.id] = false; // any other change ends Auto, as on the bulb
      if (c.brightness != null) sh.brightness = c.brightness;
      if (c.color_temp != null) sh.color_temp = c.color_temp;
      else if (c.hue != null || c.saturation != null) { sh.color_temp = 0; sh.hue = c.hue ?? sh.hue; sh.saturation = c.saturation ?? sh.saturation; }
      return wait(300).then(() => st(args.id));
    }
    case "get_logs": return Promise.resolve(clone(D.logs));
    case "clear_logs": D.logs = []; return Promise.resolve();
    case "mask_text": return Promise.resolve(args.text); // the real masking is in logger.rs
    case "log_ui":
      D.logs.push({ time: new Date().toTimeString().slice(0, 8), level: args.level, message: `UI: ${args.message}` });
      return Promise.resolve();
    case "save_log": return Promise.reject("Demo mode: saving needs the real app");
    case "check_updates": {
      const rel = (version, relation, pre) => ({ version, name: version, date: "", url: "", relation,
        body: `## What's new in ${version}\n\n- Demo release notes with **bold**, \`code\` and a [link](https://github.com)\n- Second item\n\n---\n\nPlain paragraph text.`, asset_name: `TheTimeVortex-SmartHome-${version}-x86_64.AppImage`, asset_url: "https://example.invalid/demo" });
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
    case "remove_device":
      D.cfg.devices = D.cfg.devices.filter((x) => x.id !== args.id);
      D.cfg.groups.forEach((g) => (g.members = g.members.filter((m) => m !== args.id)));
      D.cfg.groups = D.cfg.groups.filter((g) => g.members.length);
      demoTidyRooms();
      return Promise.resolve(clone(D.cfg));
    case "save_group": {
      const g = { ...args.group, name: args.group.name.trim() };
      if (!g.name) return Promise.reject("Give the group a name");
      g.members = [...new Set(g.members)].filter((m) => D.cfg.devices.some((d) => d.id === m));
      if (!g.members.length) return Promise.reject("Pick at least one device for the group");
      if (!g.id) g.id = "g" + Math.random().toString(16).slice(2, 10);
      const i = D.cfg.groups.findIndex((x) => x.id === g.id);
      if (i >= 0) D.cfg.groups[i] = g; else D.cfg.groups.push(g);
      return Promise.resolve(clone(D.cfg));
    }
    case "remove_group": D.cfg.groups = D.cfg.groups.filter((g) => g.id !== args.id); demoTidyRooms(); return Promise.resolve(clone(D.cfg));
    case "save_room": {
      const r = { ...args.room, name: args.room.name.trim() };
      if (!r.name) return Promise.reject("Give the room a name");
      const known = (m) => D.cfg.devices.some((d) => d.id === m) || D.cfg.groups.some((g) => g.id === m);
      r.members = [...new Set(r.members)].filter(known);
      if (!r.id) r.id = "r" + Math.random().toString(16).slice(2, 10);
      D.cfg.rooms.forEach((x) => { if (x.id !== r.id) x.members = x.members.filter((m) => !r.members.includes(m)); });
      const i = D.cfg.rooms.findIndex((x) => x.id === r.id);
      if (i >= 0) D.cfg.rooms[i] = r; else D.cfg.rooms.push(r);
      return Promise.resolve(clone(D.cfg));
    }
    case "remove_room": D.cfg.rooms = D.cfg.rooms.filter((r) => r.id !== args.id); return Promise.resolve(clone(D.cfg));
    case "reorder_room": {
      const r = D.cfg.rooms.find((x) => x.id === args.id);
      const rank = (m) => { const i = args.ids.indexOf(m); return i < 0 ? Infinity : i; };
      if (r) r.members = [...r.members].sort((a, b) => rank(a) - rank(b));
      return wait(150).then(() => clone(D.cfg));
    }
    case "reorder_devices":
    case "reorder_groups": {
      const key = cmd === "reorder_groups" ? "groups" : "devices";
      const rank = (x) => { const i = args.ids.indexOf(x.id); return i < 0 ? Infinity : i; };
      D.cfg[key] = [...D.cfg[key]].sort((a, b) => rank(a) - rank(b));
      return wait(150).then(() => clone(D.cfg));
    }
    case "scan_network": {
      const saved = (id) => D.cfg.devices.some((d) => d.id === id);
      const kasa = (ip, id, name) => ({ ip, protocol: "kasa", id, name, version: null, model: "KL125(US)", saved: saved(id) });
      return wait(1500).then(() => ({ found: [
        kasa("10.0.0.53", "80124869D129ED47DA648D04985964FB21F9D007", "Cartel Light"),
        kasa("10.0.0.55", "8012B3C4D5E6F708192A3B4C5D6E7F8091A2B3C4", "Fan Light"),
        { ip: "10.0.0.57", protocol: "tuya", id: "eb1a2b3c4d5e6f7a8b9c0d", name: "Desk Lamp", version: "3.3", model: null, saved: true },
        { ip: "10.0.0.59", protocol: "tuya", id: "eb9f8e7d6c5b4a3f2e1d0c", name: "Space Heater", version: "3.4", model: null, saved: true },
        { ip: "10.0.0.61", protocol: "tuya", id: null, name: null, version: null, model: null, saved: false },
        kasa("10.0.0.71", "8012A1B2C3D4E5F60718293A4B5C6D7E8F901A2B", "Desk Light"),
      ], updated: 0, config: clone(D.cfg) }));
    }
    case "kasa_lookup": return wait(400).then(() => /^\d+\.\d+\.\d+\.\d+$/.test(args.ip.trim())
      ? { id: "8012FFEEDDCCBBAA99887766554433221100AABB", name: "Hallway 1", model: "KL125(US)" }
      : Promise.reject("Enter the device's IP address first, like 10.0.0.53"));
    case "cloud_import": return wait(800).then(() => Promise.reject("Demo mode: cloud import needs the real app"));
    case "share_code": {
      const code = "SB1:" + btoa(JSON.stringify({ devices: D.cfg.devices })).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
      // Placeholder pattern instead of a real QR code (the real app draws it in Rust).
      let rects = "";
      for (let y = 0; y < 25; y++) for (let x = 0; x < 25; x++) if ((x * 7 + y * 13 + x * y) % 3 === 0) rects += `<rect x="${x + 2}" y="${y + 2}" width="1" height="1"/>`;
      return Promise.resolve({ code, count: D.cfg.devices.length, svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29"><rect width="29" height="29" fill="#fff"/>${rects}</svg>` });
    }
    case "export_start": return Promise.resolve({ code: "042917", count: D.cfg.devices.length,
      svg: `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29"><rect width="29" height="29" fill="#fff"/><rect x="3" y="3" width="7" height="7"/><rect x="19" y="3" width="7" height="7"/><rect x="3" y="19" width="7" height="7"/><rect x="13" y="13" width="3" height="3"/></svg>` });
    case "export_send": return new Promise((res, rej) => { D.cancel = () => rej("Cancelled"); setTimeout(() => res("10.0.0.42"), 4000); });
    case "firewall_open_temp": return wait(1200).then(() => { D.blocked = false; return { can_listen: true, firewall: "ufw", reason: "", commands: [], can_open_temp: false }; });
    case "firewall_close_temp": return Promise.resolve();
    case "import_check": return Promise.resolve(D.blocked
      ? { can_listen: false, firewall: "ufw", can_open_temp: true, reason: "This PC's firewall (ufw) blocks incoming connections, so the other device can't reach it. Exporting still works.",
          commands: [{ label: "Allow only over Tailscale", command: "sudo ufw allow in on tailscale0 proto tcp to any port 47820:47824 comment 'SmartHome import'" },
            { label: "Allow on every network", command: "sudo ufw allow proto tcp to any port 47820:47824 comment 'SmartHome import'" },
            { label: "Undo (remove the rule again)", command: "sudo ufw delete allow proto tcp to any port 47820:47824" }] }
      : { can_listen: true, firewall: "", reason: "", commands: [] });
    case "import_receive": return new Promise((res, rej) => { D.cancel = () => rej("Cancelled");
      setTimeout(() => res("SB1:" + btoa(JSON.stringify({ devices: D.cfg.devices })).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "")), 2500); });
    case "transfer_cancel": D.cancel?.(); return Promise.resolve();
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
