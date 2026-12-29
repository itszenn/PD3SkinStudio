const W = 256, H = 512, SHEET = 32, NAMES = { 1: "Start", 2: "Working", 3: "Success", 4: "Failed" }, IDS = Object.keys(NAMES);
const crop = $("crop").getContext("2d"), wall = $("wall").getContext("2d");
const phones = Object.fromEntries([...document.querySelectorAll(".phone")].map(b => [b.dataset.screen, b]));
let live = null, screens = {}, saved = {}, active = "1", speed = 1, frames = 12, gloss = false, savedAll = {}, smudge, ready = false, playing = true, clock = 0, mod = {};

const parts = () => screens, largest = () => [1024, Infinity]; touch = () => {}; // for film.js
const inUse = () => [{ screens, saved }, ...sets].flatMap(s => IDS.flatMap(id => [s.screens?.[id]?.source, s.saved?.[id]?.source]));

/* ---------- drawing ---------- */
const now = () => Math.floor(clock * frames) % frames;
function paint(g, s, f, x = 0, total = frames) {
  const img = s.frames[Math.floor(f * s.frames.length / total)]; // spread over all frames
  g.save();
  g.beginPath(); g.rect(x, 0, W, H); g.clip();
  g.fillStyle = s.bg; g.fillRect(x, 0, W, H);
  g.imageSmoothingQuality = "high";
  g.translate(x + W / 2 + s.x, H / 2 + s.y);
  g.rotate(s.rot * Math.PI / 180);
  g.scale(s.flip ? -s.scale : s.scale, s.scale);
  if (s.light !== 1) g.filter = `brightness(${s.light})`;
  g.drawImage(img, -img.width / 2, -img.height / 2);
  g.restore();
}
function draw() {
  if (!ready) return;
  const n = now();
  for (const id of IDS) {
    if (same("phone" + id, shown(id), n, gloss, smudge)) continue;
    const g = phones[id].firstElementChild.getContext("2d");
    paint(g, shown(id), n);
    if (gloss && smudge) {
      g.drawImage(smudge, 0, 0);
      const l = g.createLinearGradient(0, 0, W, H * .7);
      l.addColorStop(.18, "#fff0"); l.addColorStop(.3, "#ffffff2e"); l.addColorStop(.42, "#ffffff12"); l.addColorStop(.43, "#fff0");
      g.fillStyle = l; g.fillRect(0, 0, W, H);
    }
  }
  if (!same("crop", shown(active), n)) { paint(crop, shown(active), n); stale = true; }
  // The backdrop is behind all the glass, so changing it is the most work.
  if (stale && performance.now() - walled > 250) { wall.drawImage($("crop"), 0, 0, 32, 64); stale = false; walled = performance.now(); }
}
let stale = false, walled = 0;
const drawn = {};
function same(place, s, n, ...more) { // whether a place already shows this; remembers it
  const look = [s.frames[Math.floor(n * s.frames.length / frames)], ...LOOK.map(k => s[k]), ...more], was = drawn[place];
  drawn[place] = look; return !!was && look.every((v, i) => v === was[i]);
}
// While a part is being chosen, the picture under the pointer is shown.
const shown = id => live?.id === id ? { ...screens[id], frames: [live.img] } : screens[id];
let before = 0;
function loop(t) {
  if (t - before >= STEP) {
    if (playing && watched()) clock = (clock + Math.min(t - before, 100) / 1000 * speed) % 1; // speed 1 is one loop a second
    before = t; playhead();
  }
  draw(); requestAnimationFrame(loop);
}

/* ---------- state ---------- */
const box = (s, cover) => {
  const a = s.rot * Math.PI / 180, c = Math.abs(Math.cos(a)), n = Math.abs(Math.sin(a)), { width: w, height: h } = s.frames[0];
  // scale at which the turned picture covers the screen / fits into it
  return cover ? Math.max((W * c + H * n) / w, (W * n + H * c) / h) : Math.min(W / (w * c + h * n), H / (w * n + h * c));
};
const LOOK = ["x", "y", "scale", "rot", "flip", "bg", "light"];
const differs = (now, was) => ["frames", ...LOOK].some(k => now[k] !== was[k]);
const changed = id => ready && differs(screens[id], saved[id]);
// source: the opened video or GIF; clip: the part of it that is used, in seconds; origin: the file itself.
// recipe: how a picture from the mod was made. Its file is opened again when the screen is looked at.
const fresh = (frames, seconds = 0, source = null, clip = null) => ({ frames, seconds, source, clip, x: 0, y: 0, scale: 1, rot: 0, flip: false, bg: "#000000", light: 1, origin: null, recipe: null });
const waking = () => !!jobs[active]?.wake;
function edit(patch) { if (!ready || busy || waking()) return; Object.assign(screens[active], patch); sync(); }
const dirty = () => IDS.some(changed) || speed !== savedAll.speed || frames !== savedAll.frames || gloss !== savedAll.gloss || rearranged() || !!mod.mirror;
function sync() {
  for (const b of document.querySelectorAll("button, input")) if (!b.closest("dialog")) b.disabled = busy || (!ready && !b.closest("header, #setup"));
  for (const b of document.querySelectorAll("[data-screen]")) {
    const on = b.dataset.screen === active;
    b.setAttribute(b.role === "tab" ? "aria-selected" : "aria-pressed", on);
    const label = b.querySelector("span") || b;
    label.textContent = NAMES[b.dataset.screen] + (changed(b.dataset.screen) ? " •" : "");
  }
  $("thumb").style.transform = `translateX(${(active - 1) * 100}%)`;
  if (ready) {
    const s = screens[active];
    $("zoom").value = Math.log2(s.scale / box(s, true)); $("rot").value = s.rot; $("bg").value = s.bg; $("light").value = s.light; $("lightOut").textContent = Math.round(s.light * 100) + "%";
    for (const id of ["zoom", "rot", "light", "bg", "cover", "contain", "turn", "flip"]) $(id).disabled = busy || waking();
    $("zoomOut").textContent = Math.round(s.scale / box(s, true) * 100) + "%"; $("rotOut").textContent = s.rot + "°";
    $("flip").setAttribute("aria-pressed", s.flip);
    $("undo").disabled = busy || waking() || !changed(active) && !jobs[active];
    $("match").disabled = busy || cutting() || !s.seconds;
    showClip();
    if (!waking()) $("info").textContent = s.seconds ? `${s.seconds.toFixed(1)} seconds of ${s.source.kind}, split into ${frames} frames.` + (frames / s.seconds < 8 ? " Choose more frames or a shorter part for smoother motion." : "")
      : s.frames.length === 1 ? "A still picture. Use a GIF or video to make it move." : "This is what the mod shows now.";
    $("speed").value = speed; $("speedOut").textContent = speed.toFixed(2);
    $("apply").disabled = busy || cutting() || !dirty();
    $("frames").value = frames; $("frames").disabled = $("toAll").disabled = busy || cutting(); $("gloss").checked = gloss;
    $("reset").disabled = busy || cutting() || !mod.canReset;
    showSets();
  }
  $("folderName").textContent = mod.folder ? last(mod.folder) : "";
  $("folder").title = mod.folder || "Choose the mod folder";
  $("master").hidden = mod.master !== false;
  $("make").hidden = !ready || mod.own; // while a mod of someone else is open
  if (ready && dirty()) $("make").disabled = true;
  $("play").setAttribute("aria-pressed", playing); $("play").textContent = playing ? "Pause preview" : "Play preview";
  document.querySelectorAll("input[type=range]").forEach(r => r.style.setProperty("--p", (r.value - r.min) / (r.max - r.min) * 100 + "%"));
}

/* ---------- picture sets ---------- */
// The set being edited is in the variables at the top, the others wait here. from: its number in the mod, or null.
let sets = [], current = 0, applied = 1, recipes = new Map(); // recipes: by the print of a set
const copies = list => Object.fromEntries(IDS.map(id => [id, { ...list[id] }]));
const stash = () => { if (sets[current]) Object.assign(sets[current], { screens, saved, speed, frames, gloss, savedAll }); };
const edited = s => s.from === null || !!s.screens && (IDS.some(id => differs(s.screens[id], s.saved[id])) || ["speed", "frames", "gloss"].some(k => s[k] !== s.savedAll[k]));
const rearranged = () => sets.length !== applied || sets.some((s, i) => s.from !== i || (i !== current && edited(s)));
const several = () => mod.most > 1 && mod.ue4ss === true;
let seen = -1, seenOf = 0;
function showSets() {
  const box = $("setList");
  if (box.children.length !== sets.length) box.replaceChildren(...sets.map(() => {
    const b = document.createElement("button"), c = document.createElement("canvas"), n = document.createElement("span");
    c.width = 84; c.height = 100; b.append(c, n); b.onclick = () => openSet([...box.children].indexOf(b)); return b;
  }));
  sets.forEach((s, i) => {
    const b = box.children[i], g = b.firstElementChild.getContext("2d");
    if (i === current) { s.icon ||= new OffscreenCanvas(W, H); paint(s.icon.getContext("2d"), screens[1], 0); }
    g.clearRect(0, 0, 84, 100); if (s.icon) g.drawImage(s.icon, 0, 60, W, W * 100 / 84, 0, 0, 84, 100);
    b.lastElementChild.textContent = i + 1; b.setAttribute("aria-label", `Set ${i + 1}`); b.setAttribute("aria-pressed", i === current);
    b.disabled = busy || cutting();
  });
  if (seen !== current || seenOf !== sets.length) { seen = current; seenOf = sets.length; reveal(current); }
  $("addSet").disabled = busy || cutting() || !several() || sets.length >= mod.most;
  $("addSet").title = several() && sets.length >= mod.most ? `Up to ${mod.most} sets` : "Add a picture set";
  $("removeSet").disabled = busy || cutting() || sets.length < 2;
  $("setHint").textContent = sets.length > 1 ? "The phone shows the next set each time you take it out, then starts again at set 1."
    : several() ? "Press + to add another set. The phone then shows the next set each time you take it out."
    : mod.most > 1 ? "More picture sets need UE4SS in the game folder." : "More picture sets need your own mod. Press My own mod below.";
}
async function read(s) { // gets the pictures of a set from the mod
  const data = await api("sheet?n=" + s.from), counts = new Uint8Array(data, 0, IDS.length), sheet = await createImageBitmap(new Blob([new Uint8Array(data, IDS.length)]));
  smudge ||= await createImageBitmap(new Blob([await api("smudge")]));
  let n = 0; s.saved = {};
  for (let r = 0; r < IDS.length; r++) {
    const list = [];
    for (let f = 0; f < counts[r]; f++, n++) list.push(await createImageBitmap(sheet, n % SHEET * W, Math.floor(n / SHEET) * H, W, H));
    s.saved[IDS[r]] = { ...fresh(list), recipe: recipes.get(s.print)?.[IDS[r]] || null };
  }
  sheet.close(); s.screens = copies(s.saved);
}
async function enter(i) { // makes a set the one that is edited
  const s = sets[i], old = sets[current];
  if (!s.screens) await read(s);
  stash();
  // Pictures take much memory, and those in the mod can be read again.
  if (old && old !== s && !edited(old) && IDS.every(id => !old.screens[id].origin || recipes.get(old.print)?.[id])) old.screens = old.saved = null;
  current = i; ({ screens, saved, speed, frames, gloss, savedAll } = s);
  for (const id of IDS) stop(id);
  live = filmOf = null; clock = 0; ready = true; tidy(); wake();
}
const openSet = i => i === current ? undefined : task($("open"), "Reading…", () => enter(i));
async function load(state) {
  setup(state); live = null; for (const id of IDS) stop(id);
  if (state.missing) { mod = state; ready = false; return; }
  recipes = await Originals.recall();
  const list = state.sets.map((v, from) => ({ from, ...v, savedAll: { speed: v.speed, frames: v.frames, gloss: v.gloss } }));
  await read(list[0]);
  mod = state; sets = []; $("setList").replaceChildren(); sets = list; current = -1; applied = list.length;
  await enter(0);
  icons(list);
}
async function icons(list) { // small pictures of the sets that are not open
  for (const s of list) {
    if (s.icon || s === sets[current]) continue;
    try { const img = await createImageBitmap(await api("thumb?n=" + s.from)); if (sets !== list) return; s.icon ||= new OffscreenCanvas(W, H); s.icon.getContext("2d").drawImage(img, 0, 0); } catch { return; }
    if (!busy) sync();
  }
}

/* ---------- reading pictures ---------- */
// Opens the file of a screen again and makes the same pictures from it. False when it was stopped.
async function rouse(id, job) {
  const r = screens[id].recipe, look = Object.fromEntries(LOOK.map(k => [k, r[k]])), on = () => !job.wake || jobs[id] === job;
  let s;
  if (r.clip) {
    let source = [...sources].find(x => x.origin?.id === r.id);
    if (!source) {
      source = await openFile(await Originals.file(r.id)); source.origin = { id: r.id };
      source.view = clamp(r.clip.start + r.clip.length / 2 - source.span / 2, 0, source.duration - source.span);
    }
    job.source = source;
    const list = on() && await take(source, r.clip, on);
    if (!list) return false;
    s = fresh(list, r.clip.length, source, r.clip); s.origin = source.origin;
    if (!source.strip) films(source);
  } else {
    s = fresh([await shrink(await createImageBitmap(await Originals.file(r.id)))]); s.origin = { id: r.id };
    if (!on()) return false;
  }
  Object.assign(s, look);
  if (saved[id].recipe === r) saved[id] = { ...s };
  screens[id] = s; return true;
}
const forget = id => { screens[id].recipe = null; saved[id].recipe = null; toast("The original file of this screen could not be opened. Please add it again.", true); };
async function wake(id = active) {
  if (!ready || !screens[id]?.recipe || jobs[id] || drafts[id]) return;
  const job = jobs[id] = { wake: true }; $("info").textContent = "Opening your file again…"; sync();
  try { await rouse(id, job); } catch { if (jobs[id] === job) forget(id); }
  if (jobs[id] === job) { stop(id); sync(); }
}
async function put(file) {
  if (!file || !ready) return;
  await task($("open"), "Reading…", async () => {
    const id = active, had = frames;
    let s;
    try {
      const source = await openFile(file), from = origin(file);
      if (source) {
        source.origin = from;
        if (!IDS.some(k => screens[k].seconds || screens[k].recipe)) frames = 128; // the first animation of a set
        const clip = { start: 0, length: Math.min(source.first, source.duration) };
        s = fresh(await take(source, clip), clip.length, source, clip);
      } else s = fresh([await shrink(await createImageBitmap(file))]);
      s.origin = from;
    } catch {
      frames = had; tidy();
      throw new Error(isVideo(file) ? "This video cannot be opened. Please use an MP4 (H.264) or WebM video." : "This file cannot be opened. Please use a PNG, JPG, GIF or WebP picture, or an MP4 or WebM video.");
    }
    stop(id); s.scale = box(s, true); screens[id] = s; clock = 0; tidy();
    if (!s.source) return;
    // The speed is shared, so it only follows this file when no other new animation needs it.
    if (!IDS.some(k => k !== id && screens[k].seconds)) speed = natural(s);
    films(s.source);
  });
}
/* ---------- controls ---------- */
document.querySelectorAll("[data-screen]").forEach(b => b.onclick = () => { active = b.dataset.screen; sync(); wake(); });
$("open").onclick = () => $("file").click();
$("file").onchange = e => { put(e.target.files[0]); e.target.value = ""; };
$("zoom").oninput = e => edit({ scale: box(screens[active], true) * 2 ** +e.target.value });
$("rot").oninput = e => edit({ rot: +e.target.value });
$("light").oninput = e => edit({ light: +e.target.value });
$("cover").onclick = () => edit({ scale: box(screens[active], true), x: 0, y: 0 });
$("contain").onclick = () => edit({ scale: box(screens[active], false), x: 0, y: 0 });
$("turn").onclick = () => { const s = screens[active], k = s.scale / box(s, true); s.rot = s.rot + 90 > 180 ? s.rot - 270 : s.rot + 90; edit({ scale: k * box(s, true) }); };
$("flip").onclick = () => edit({ flip: !screens[active].flip });
$("bg").oninput = e => edit({ bg: e.target.value });
$("undo").onclick = () => {
  const s = screens[active];
  if (s.source && speed === natural(s)) speed = savedAll.speed; // was set for this file
  stop(active);
  edit({ ...saved[active] }); wake();
};
$("toAll").onclick = () => { for (const id of IDS) if (id !== active) screens[id] = { ...screens[active] }; sync(); toast("All four screens now have this picture."); };
$("play").onclick = () => { playing = !playing; sync(); };
$("gloss").onchange = e => { gloss = e.target.checked; sync(); };
$("frames").onchange = e => {
  frames = +e.target.value;
  task($("open"), "Reading…", async () => { // split animations again, each one once
    const done = new Map();
    for (const id of IDS) {
      if (screens[id].recipe?.clip) { try { await rouse(id, {}); } catch { forget(id); } continue; }
      const s = screens[id]; if (!s.seconds) continue;
      if (!done.has(s.frames)) done.set(s.frames, await take(s.source, s.clip));
      screens[id] = { ...s, frames: done.get(s.frames) };
    }
  });
};
$("speed").oninput = e => { speed = +e.target.value; sync(); };
$("match").onclick = () => { speed = natural(screens[active]); sync(); };

let drag;
$("crop").onpointerdown = e => { if (!ready || busy) return; const s = screens[active]; drag = { x: e.clientX, y: e.clientY, sx: s.x, sy: s.y }; $("crop").setPointerCapture(e.pointerId); };
$("crop").onpointermove = e => { if (!drag) return; const k = W / $("crop").clientWidth; edit({ x: drag.sx + (e.clientX - drag.x) * k, y: drag.sy + (e.clientY - drag.y) * k }); };
$("crop").onpointerup = $("crop").onpointercancel = () => { drag = null; };
$("crop").addEventListener("wheel", e => {
  e.preventDefault(); if (!ready) return;
  const s = screens[active], b = box(s, true), next = Math.min(4 * b, Math.max(b / 4, s.scale * 2 ** (-e.deltaY / 600))), k = next / s.scale, r = $("crop").getBoundingClientRect();
  const px = (e.clientX - r.left) / r.width * W - W / 2, py = (e.clientY - r.top) / r.height * H - H / 2;
  edit({ scale: next, x: px - (px - s.x) * k, y: py - (py - s.y) * k });
}, { passive: false });
$("crop").onkeydown = e => {
  const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
  if (!d || !ready) return;
  e.preventDefault(); const k = e.shiftKey ? 10 : 1, s = screens[active]; edit({ x: s.x + d[0] * k, y: s.y + d[1] * k });
};
let depth = 0;
const files = e => e.dataTransfer?.types.includes("Files");
addEventListener("dragenter", e => { if (files(e)) { depth++; $("drop").firstElementChild.textContent = `Drop on ${NAMES[active]}`; $("drop").className = "on"; } });
addEventListener("dragleave", e => { if (files(e) && --depth <= 0) { depth = 0; $("drop").className = ""; } });
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => { e.preventDefault(); depth = 0; $("drop").className = ""; put(e.dataTransfer.files[0]); });
addEventListener("paste", e => put([...e.clipboardData.files].find(f => f.type.startsWith("image/") || isVideo(f))));

$("addSet").onclick = () => task($("addSet"), "+", async () => {
  sets.push({ from: null, screens: copies(screens), saved: copies(screens), speed, frames, gloss, savedAll: { speed, frames, gloss } });
  await enter(sets.length - 1); toast(`Set ${sets.length} added. It starts as a copy, so choose its pictures.`);
});
$("removeSet").onclick = () => task($("removeSet"), "Remove", async () => {
  const n = current + 1, next = Math.min(current, sets.length - 2), left = sets.filter((_, i) => i !== current);
  if (!left[next].screens) await read(left[next]);
  sets.splice(current, 1); current = -1; await enter(next); toast(`Set ${n} removed. Apply to keep the change.`);
});

async function send(s, ids, count) { // the pictures of a set, in rows
  const c = new OffscreenCanvas(SHEET * W, H), g = c.getContext("2d"), total = ids.reduce((n, id) => n + count(id), 0);
  let n = 0;
  for (const id of ids) for (let f = 0; f < count(id); f++) {
    paint(g, s.screens[id], f, n % SHEET * W, s.frames);
    if (++n % SHEET && n < total) continue;
    await api("row?n=" + Math.floor((n - 1) / SHEET), raw(c)); $("apply").textContent = `Applying… ${Math.round(n / total * 100)}%`;
  }
}
$("apply").onclick = () => task($("apply"), "Applying…", async () => {
  stash();
  const list = []; let n = 0;
  for (const s of sets) {
    if (!edited(s)) { list.push("k" + s.from); continue; }
    const ids = s.from === null || s.frames !== s.savedAll.frames ? IDS : IDS.filter(id => differs(s.screens[id], s.saved[id]));
    const count = id => s.screens[id].frames.length > 1 ? s.frames : 1;
    await send(s, ids, count);
    await api(`draft?draft=${n}&from=${s.from ?? "new"}&screens=${ids.map(id => id + ":" + count(id)).join()}&speed=${s.speed}&frames=${s.frames}&gloss=${+s.gloss}`, "");
    list.push("d" + n++);
  }
  mod = await api("apply?sets=" + list.join(), "");
  const notes = new Map(), blobs = new Map();
  sets.forEach((s, i) => {
    const note = s.screens ? Object.fromEntries(IDS.map(id => [id, made(s.screens[id], ["clip", ...LOOK])])) : recipes.get(s.print);
    if (s.screens) for (const id of IDS) { const o = s.screens[id].origin; if (o?.blob) blobs.set(o.id, o.blob); }
    s.print = mod.sets[i].print;
    if (note && Object.values(note).some(Boolean)) notes.set(s.print, note);
  });
  recipes = notes;
  let kept = true; try { await Originals.keep(mod.folder, notes, blobs); } catch { kept = false; recipes = new Map(); }
  sets.forEach((s, i) => { s.from = i; if (s.screens) { s.saved = copies(s.screens); s.savedAll = { speed: s.speed, frames: s.frames, gloss: s.gloss }; } });
  applied = sets.length; ({ saved, savedAll } = sets[current]); tidy();
  toast(kept ? "Applied. Restart the game to see it." : NOT_KEPT, !kept);
});
$("reset").onclick = () => {
  const d = $("confirm"); d.returnValue = ""; d.showModal();
  d.onclose = () => { if (d.returnValue === "yes") task($("reset"), "Resetting…", async () => { await load(await api("reset", "")); toast("Back to the sample pictures."); }); };
};
const choose = b => task(b, "Choosing…", async () => { const s = await api("folder", ""); if (!s.cancelled) await load(s); });
$("folder").onclick = () => choose($("folder").lastElementChild);
$("pick").onclick = () => choose($("pick"));
const make = b => task(b, "Making…", async () => { await load(await api("install", "")); toast("This is your own phone mod. Now choose a picture."); });
$("install").onclick = () => make($("install"));
$("make").onclick = () => make($("make"));

(async () => {
  busy = true; sync();
  try { await load(await api("state")); } catch (e) { toast(e.message, true); }
  busy = false; sync(); requestAnimationFrame(loop);
})();
