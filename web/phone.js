const W = 256, H = 512, SHEET = 32, NAMES = { 1: "Start", 2: "Working", 3: "Success", 4: "Failed" }, IDS = Object.keys(NAMES);
const crop = $("crop").getContext("2d"), wall = $("wall").getContext("2d");
const phones = Object.fromEntries([...document.querySelectorAll(".phone")].map(b => [b.dataset.screen, b]));
let live = null, screens = {}, saved = {}, active = "1", speed = 1, frames = 12, gloss = false, savedAll = {}, smudge, ready = false, playing = true, clock = 0, mod = {};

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
  g.drawImage(img, -img.width / 2, -img.height / 2);
  g.restore();
}
function draw() {
  if (!ready) return;
  for (const id of IDS) {
    const g = phones[id].firstElementChild.getContext("2d");
    paint(g, shown(id), now());
    if (gloss && smudge) {
      g.drawImage(smudge, 0, 0);
      const l = g.createLinearGradient(0, 0, W, H * .7);
      l.addColorStop(.18, "#fff0"); l.addColorStop(.3, "#ffffff2e"); l.addColorStop(.42, "#ffffff12"); l.addColorStop(.43, "#fff0");
      g.fillStyle = l; g.fillRect(0, 0, W, H);
    }
  }
  paint(crop, shown(active), now());
  wall.drawImage($("crop"), 0, 0, 32, 64);
}
// While a part is being chosen, the picture under the pointer is shown.
const shown = id => live?.id === id ? { ...screens[id], frames: [live.img] } : screens[id];
let before = 0;
function loop(t) {
  if (playing) clock = (clock + Math.min(t - before, 100) / 1000 * speed) % 1; // speed 1 is one loop a second
  before = t; draw(); playhead(); requestAnimationFrame(loop);
}

/* ---------- state ---------- */
const box = (s, cover) => {
  const a = s.rot * Math.PI / 180, c = Math.abs(Math.cos(a)), n = Math.abs(Math.sin(a)), { width: w, height: h } = s.frames[0];
  // scale at which the turned picture covers the screen / fits into it
  return cover ? Math.max((W * c + H * n) / w, (W * n + H * c) / h) : Math.min(W / (w * c + h * n), H / (w * n + h * c));
};
const differs = (now, was) => ["frames", "x", "y", "scale", "rot", "flip", "bg"].some(k => now[k] !== was[k]);
const changed = id => ready && differs(screens[id], saved[id]);
// source: the opened video or GIF; clip: the part of it that is used, in seconds
const fresh = (frames, seconds = 0, source = null, clip = null) => ({ frames, seconds, source, clip, x: 0, y: 0, scale: 1, rot: 0, flip: false, bg: "#000000" });
function edit(patch) { if (!ready || busy) return; Object.assign(screens[active], patch); sync(); }
const dirty = () => IDS.some(changed) || speed !== savedAll.speed || frames !== savedAll.frames || gloss !== savedAll.gloss || rearranged();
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
    $("zoom").value = Math.log2(s.scale / box(s, true)); $("rot").value = s.rot; $("bg").value = s.bg;
    $("zoomOut").textContent = Math.round(s.scale / box(s, true) * 100) + "%"; $("rotOut").textContent = s.rot + "°";
    $("flip").setAttribute("aria-pressed", s.flip);
    $("undo").disabled = busy || !changed(active) && !jobs[active];
    $("match").disabled = busy || cutting() || !s.seconds;
    showClip();
    $("info").textContent = s.seconds ? `${s.seconds.toFixed(1)} seconds of ${s.source.kind}, split into ${frames} frames.` + (frames / s.seconds < 8 ? " Choose more frames or a shorter part for smoother motion." : "")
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
let sets = [], current = 0, applied = 1;
const copies = list => Object.fromEntries(IDS.map(id => [id, { ...list[id] }]));
const stash = () => { if (sets[current]) Object.assign(sets[current], { screens, saved, speed, frames, gloss, savedAll }); };
const edited = s => s.from === null || !!s.screens && (IDS.some(id => differs(s.screens[id], s.saved[id])) || ["speed", "frames", "gloss"].some(k => s[k] !== s.savedAll[k]));
const rearranged = () => sets.length !== applied || sets.some((s, i) => s.from !== i || (i !== current && edited(s)));
const several = () => mod.most > 1 && mod.ue4ss === true;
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
    s.saved[IDS[r]] = fresh(list);
  }
  sheet.close(); s.screens = copies(s.saved);
}
async function enter(i) { // makes a set the one that is edited
  const s = sets[i], old = sets[current];
  if (!s.screens) await read(s);
  stash();
  // Pictures take much memory, and those in the mod can be read again.
  if (old && old !== s && !edited(old) && !IDS.some(id => old.screens[id].source)) old.screens = old.saved = null;
  current = i; ({ screens, saved, speed, frames, gloss, savedAll } = s);
  for (const id of IDS) stop(id);
  live = filmOf = null; clock = 0; ready = true; tidy();
}
const openSet = i => i === current ? undefined : task($("open"), "Reading…", () => enter(i));
async function load(state) {
  setup(state); live = null; for (const id of IDS) stop(id);
  if (state.missing) { mod = state; ready = false; return; }
  const list = state.sets.map((v, from) => ({ from, ...v, savedAll: { ...v } }));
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
const LONGEST = 10, SHORTEST = .2; // seconds; 10 is the slowest speed
const isVideo = f => f.type.startsWith("video/") || /\.(mp4|m4v|mov|webm|mkv)$/i.test(f.name);
async function shrink(img, max = 1024) { // large originals would use too much memory
  const w = img.videoWidth || img.displayWidth || img.width, h = img.videoHeight || img.displayHeight || img.height, k = Math.min(1, max / Math.max(w, h));
  return createImageBitmap(img, { resizeWidth: Math.max(1, Math.round(w * k)), resizeHeight: Math.max(1, Math.round(h * k)), resizeQuality: "high" });
}
function until(v, event, act) {
  return new Promise((yes, no) => {
    const timer = setTimeout(() => no(new Error("timeout")), 20000), end = f => () => { clearTimeout(timer); v.onerror = v["on" + event] = null; f(); };
    v["on" + event] = end(yes); v.onerror = end(() => no(new Error("unreadable")));
    act();
  });
}
// A source gives the picture at any time: at(seconds, largest side). It reads one at a time.
const inTurn = read => { let last = Promise.resolve(); return (...a) => last = last.catch(() => {}).then(() => read(...a)); };
async function openVideo(file) {
  const v = document.createElement("video"), url = URL.createObjectURL(file);
  const close = () => { v.removeAttribute("src"); v.load(); URL.revokeObjectURL(url); };
  v.muted = true; v.preload = "auto";
  try {
    await until(v, "loadeddata", () => { v.src = url; });
    if (!v.videoWidth) throw new Error("no picture"); // sound only, or a format Windows cannot show
    if (!isFinite(v.duration)) await until(v, "seeked", () => { v.currentTime = 1e7; }); // recordings that do not store their length
  } catch (e) { close(); throw e; }
  const duration = v.duration;
  const at = inTurn(async (t, max) => { await until(v, "seeked", () => { v.currentTime = Math.min(t, duration); }); return shrink(v, max); });
  return { kind: "video", duration, longest: Math.min(LONGEST, duration), first: 3, at, close };
}
async function openGif(file) { // null when the picture does not move
  if (!window.ImageDecoder || !await ImageDecoder.isTypeSupported(file.type)) return null;
  const d = new ImageDecoder({ data: await file.arrayBuffer(), type: file.type }), ends = [];
  let total = 0;
  try {
    await d.completed; await d.tracks.ready;
    const count = d.tracks.selectedTrack.frameCount;
    for (let i = 0; i < count && count > 1; i++) {
      const { image } = await d.decode({ frameIndex: i });
      total += (image.duration || 100000) / 1e6; ends.push(total); image.close();
    }
  } catch (e) { d.close(); throw e; }
  if (!ends.length) { d.close(); return null; }
  const at = inTurn(async (t, max) => {
    const i = ends.findIndex(e => e > t), { image } = await d.decode({ frameIndex: i < 0 ? ends.length - 1 : i });
    try { return await shrink(image, max); } finally { image.close(); }
  });
  return { kind: "GIF", duration: total, longest: total, first: total, at, close: () => d.close() };
}
// The pictures of one part, at even steps. Gives up when `wanted` says so.
async function take(source, clip, wanted = () => true) {
  const list = [];
  for (let f = 0; f < frames; f++) {
    list.push(await source.at(clip.start + (f + .5) * clip.length / frames));
    if (!wanted()) return null;
    const done = Math.round((f + 1) / frames * 100) + "%";
    if (busy) $("open").textContent = `Reading… ${done}`; else if (jobs[active]) $("picked").textContent = `Updating… ${done}`;
  }
  return list;
}
const sources = new Set();
function tidy() { // closes files no screen uses any more
  const used = new Set([{ screens, saved }, ...sets].flatMap(s => IDS.flatMap(id => [s.screens?.[id]?.source, s.saved?.[id]?.source])));
  for (const s of sources) if (!used.has(s)) { sources.delete(s); s.close(); }
}
async function put(file) {
  if (!file || !ready) return;
  await task($("open"), "Reading…", async () => {
    const id = active;
    let s;
    try {
      const source = isVideo(file) ? await openVideo(file) : await openGif(file);
      if (source) {
        sources.add(source);
        source.span = source.duration > 20 && source.kind === "video" ? 15 : source.duration; source.view = 0;
        const clip = { start: 0, length: Math.min(source.first, source.duration) };
        s = fresh(await take(source, clip), clip.length, source, clip);
      } else s = fresh([await shrink(await createImageBitmap(file))]);
    } catch {
      tidy();
      throw new Error(isVideo(file) ? "This video cannot be opened. Please use an MP4 (H.264) or WebM video." : "This file cannot be opened. Please use a PNG, JPG, GIF or WebP picture, or an MP4 or WebM video.");
    }
    stop(id); s.scale = box(s, true); screens[id] = s; clock = 0; tidy();
    if (!s.source) return;
    // The speed is shared, so it only follows this file when no other new animation needs it.
    if (!IDS.some(k => k !== id && screens[k].seconds)) speed = natural(s);
    film(s.source, "strip"); if (s.source.span < s.source.duration) film(s.source, "whole");
  });
}
const natural = s => Math.min(6, Math.max(.1, Math.round(100 / s.seconds) / 100));

/* ---------- choosing a part ---------- */
const jobs = {}, drafts = {}; // per screen: a part being read, and a part not in use yet
const cutting = () => IDS.some(id => jobs[id] || drafts[id]);
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const time = t => { const m = Math.floor((t + .05) / 60), s = Math.max(0, t - m * 60).toFixed(1); return m ? `${m}:${s.padStart(4, "0")}` : `${s} s`; };
function stop(id) { delete jobs[id]; delete drafts[id]; if (live?.id === id) live = null; }

// Small pictures along the time line.
async function film(source, key) {
  const c = new OffscreenCanvas(928, key === "strip" ? 112 : 56), g = c.getContext("2d"), job = source[key + "Job"] = {};
  const [from, length] = key === "strip" ? [source.view, source.span] : [0, source.duration];
  source[key] = c;
  try {
    const { width, height } = await source.at(from, 240), n = clamp(Math.round(c.width / (c.height * width / height)), 5, 16);
    for (let i = 0; i < n; i++) {
      const img = await source.at(from + (i + .5) * length / n, 240);
      if (source[key + "Job"] !== job) return;
      const w = c.width / n, k = Math.max(w / img.width, c.height / img.height);
      g.save(); g.beginPath(); g.rect(i * w, 0, w + 1, c.height); g.clip();
      g.drawImage(img, i * w + (w - img.width * k) / 2, (c.height - img.height * k) / 2, img.width * k, img.height * k);
      g.restore(); img.close(); showFilm();
    }
  } catch { /* the file was closed */ }
}
function showFilm() {
  const s = screens[active].source; if (!s) return;
  for (const key of ["strip", "whole"]) {
    const g = $(key).getContext("2d"); g.clearRect(0, 0, 928, 112);
    if (s[key]) g.drawImage(s[key], 0, 0);
  }
}
const place = (el, from, to) => { el.style.left = from * 100 + "%"; el.style.width = (to - from) * 100 + "%"; };
let filmOf = null;
function showClip() {
  const s = screens[active], c = drafts[active] || s.clip, src = s.source;
  $("clip").hidden = !src; if (!src) { filmOf = null; return; }
  if (filmOf !== src) { filmOf = src; showFilm(); }
  const a = (c.start - src.view) / src.span, b = (c.start + c.length - src.view) / src.span;
  place($("part"), a, b); place($("dimLeft"), 0, clamp(a, 0, 1)); place($("dimRight"), clamp(b, 0, 1), 1);
  $("wholeBox").hidden = src.span >= src.duration;
  $("how").textContent = "Drag the ends to trim, or the middle to move." + ($("wholeBox").hidden ? "" : " Click the small strip to jump anywhere in the video.");
  place($("spot"), c.start / src.duration, (c.start + c.length) / src.duration);
  $("range").textContent = `${time(c.start)} – ${time(c.start + c.length)}`;
  $("picked").textContent = jobs[active] ? "Updating…" : `${c.length.toFixed(1)} s of ${time(src.duration)}` + (c.length > src.longest - .05 && src.longest < src.duration ? " (longest)" : "");
  for (const [part, value] of [["start", c.start], ["end", c.start + c.length], ["move", c.start]]) {
    const e = document.querySelector(`#part [data-part=${part}]`);
    e.setAttribute("aria-valuemin", 0); e.setAttribute("aria-valuemax", src.duration.toFixed(1)); e.setAttribute("aria-valuenow", value.toFixed(1)); e.setAttribute("aria-valuetext", time(value));
  }
}
function playhead() {
  const s = ready && screens[active];
  $("head").hidden = !s?.source || !!drafts[active];
  if (!$("head").hidden) $("head").style.left = clock * 100 + "%";
}
// Moves one end or the whole part to a time. Stays inside the time line that is shown.
function moved(src, c, part, t, whole = false) {
  const low = whole ? 0 : src.view, high = whole ? src.duration : src.view + src.span, least = Math.min(SHORTEST, src.duration), end = c.start + c.length;
  if (part === "start") { const start = clamp(t, Math.max(low, end - src.longest), end - least); return { start, length: end - start }; }
  if (part === "end") return { start: c.start, length: clamp(t, c.start + least, Math.min(high, c.start + src.longest)) - c.start };
  return { start: clamp(t, low, Math.max(low, high - c.length)), length: c.length };
}
let wanted = null, looking = false;
async function look(id, t) { // shows the picture at a time; only the newest wish counts
  wanted = { id, t }; if (looking) return;
  looking = true;
  while (wanted) {
    const w = wanted, src = screens[w.id].source; wanted = null;
    try { const img = src && await src.at(clamp(w.t, 0, src.duration - .01)); if (img && drafts[w.id]) live = { id: w.id, img }; } catch { /* the file was closed */ }
  }
  looking = false;
}
function draft(id, clip, part) {
  delete jobs[id]; drafts[id] = clip;
  look(id, part === "end" ? clip.start + clip.length - .02 : clip.start); sync();
}
async function use(id) { // reads the pictures of the chosen part
  const clip = drafts[id], old = screens[id], src = old.source; if (!clip) return;
  if (src.span < src.duration && (clip.start < src.view + 1 || clip.start + clip.length > src.view + src.span - 1 || src.stale)) {
    const view = clamp(clip.start + clip.length / 2 - src.span / 2, 0, src.duration - src.span);
    if (view !== src.view || src.stale) { src.view = view; src.stale = false; film(src, "strip"); showFilm(); }
  }
  if (clip.start === old.clip.start && clip.length === old.clip.length) { stop(id); sync(); return; }
  const job = jobs[id] = {}, follow = speed === natural(old); sync();
  try {
    const list = await take(src, clip, () => jobs[id] === job);
    if (!list) return;
    screens[id] = { ...screens[id], frames: list, seconds: clip.length, clip };
    if (follow) speed = natural(screens[id]);
    if (id === active) clock = 0;
  } catch { if (jobs[id] === job) toast("This part cannot be read. Please choose another one.", true); }
  if (jobs[id] === job) { stop(id); sync(); }
}
let trim = null, later;
function grab(e, whole) {
  const s = screens[active]; if (busy || !s.source || e.button) return;
  const src = s.source, el = e.currentTarget, r = $(whole ? "whole" : "strip").getBoundingClientRect(), len = whole ? src.duration : src.span;
  const at = x => (whole ? 0 : src.view) + (x - r.left) / r.width * len, c = { ...(drafts[active] || s.clip) }, t = at(e.clientX);
  let part = !whole && e.target.closest("[data-part]")?.dataset.part, hold;
  if (part) hold = t - (part === "end" ? c.start + c.length : c.start);
  else { part = "move"; hold = whole && t > c.start && t < c.start + c.length ? t - c.start : c.length / 2; } // outside: the part jumps there
  clearTimeout(later);
  trim = { id: active, go(x) {
    const next = moved(src, c, part, at(x) - hold, whole);
    if (whole) { src.view = clamp(next.start + next.length / 2 - src.span / 2, 0, src.duration - src.span); if (!src.stale) { src.stale = true; src.stripJob = null; src.strip = null; showFilm(); } }
    draft(this.id, next, part);
  } };
  el.setPointerCapture(e.pointerId); e.preventDefault();
  e.target.closest("[tabindex]")?.focus({ preventScroll: true });
  trim.go(e.clientX);
}
for (const [box, whole] of [["trim", false], ["wholeBox", true]]) {
  $(box).onpointerdown = e => grab(e, whole);
  const drop = () => { if (!trim) return; const { id } = trim; trim = null; use(id); };
  $(box).onpointermove = e => e.buttons ? trim?.go(e.clientX) : drop(); // the button may be let go outside the window
  $(box).onpointerup = $(box).onpointercancel = $(box).onlostpointercapture = drop;
  addEventListener("blur", drop);
}
$("part").onkeydown = e => {
  const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key], part = e.target.dataset.part, id = active, s = screens[id];
  if (!d || !part || !s.source || busy) return;
  e.preventDefault();
  const c = drafts[id] || s.clip, step = d * (e.shiftKey ? 1 : .1);
  draft(id, moved(s.source, c, part, (part === "end" ? c.start + c.length : c.start) + step, true), part);
  clearTimeout(later); later = setTimeout(use, 350, id);
};

/* ---------- controls ---------- */
document.querySelectorAll("[data-screen]").forEach(b => b.onclick = () => { active = b.dataset.screen; sync(); });
$("open").onclick = () => $("file").click();
$("file").onchange = e => { put(e.target.files[0]); e.target.value = ""; };
$("zoom").oninput = e => edit({ scale: box(screens[active], true) * 2 ** +e.target.value });
$("rot").oninput = e => edit({ rot: +e.target.value });
$("cover").onclick = () => edit({ scale: box(screens[active], true), x: 0, y: 0 });
$("contain").onclick = () => edit({ scale: box(screens[active], false), x: 0, y: 0 });
$("turn").onclick = () => { const s = screens[active], k = s.scale / box(s, true); s.rot = s.rot + 90 > 180 ? s.rot - 270 : s.rot + 90; edit({ scale: k * box(s, true) }); };
$("flip").onclick = () => edit({ flip: !screens[active].flip });
$("bg").oninput = e => edit({ bg: e.target.value });
$("undo").onclick = () => {
  const s = screens[active];
  if (s.source && speed === natural(s)) speed = savedAll.speed; // was set for this file
  stop(active);
  edit({ ...saved[active] });
};
$("toAll").onclick = () => { for (const id of IDS) if (id !== active) screens[id] = { ...screens[active] }; sync(); toast("All four screens now have this picture."); };
$("play").onclick = () => { playing = !playing; sync(); };
$("gloss").onchange = e => { gloss = e.target.checked; sync(); };
$("frames").onchange = e => {
  frames = +e.target.value;
  task($("open"), "Reading…", async () => { // split animations again, each one once
    const done = new Map();
    for (const id of IDS) {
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

async function packed(s, ids, count) { // the pictures of a set, side by side
  if (!ids.length) return "";
  const total = ids.reduce((n, id) => n + count(id), 0), c = new OffscreenCanvas(SHEET * W, Math.ceil(total / SHEET) * H), g = c.getContext("2d");
  let n = 0;
  for (const id of ids) for (let f = 0; f < count(id); f++, n++) { g.setTransform(1, 0, 0, 1, 0, Math.floor(n / SHEET) * H); paint(g, s.screens[id], f, n % SHEET * W, s.frames); }
  return c.convertToBlob();
}
$("apply").onclick = () => task($("apply"), "Applying…", async () => {
  stash();
  const list = []; let n = 0;
  for (const s of sets) {
    if (!edited(s)) { list.push("k" + s.from); continue; }
    const ids = s.from === null || s.frames !== s.savedAll.frames ? IDS : IDS.filter(id => differs(s.screens[id], s.saved[id]));
    const count = id => s.screens[id].frames.length > 1 ? s.frames : 1;
    await api(`draft?draft=${n}&from=${s.from ?? "new"}&screens=${ids.map(id => id + ":" + count(id)).join()}&speed=${s.speed}&frames=${s.frames}&gloss=${+s.gloss}`, await packed(s, ids, count));
    list.push("d" + n++);
  }
  mod = await api("apply?sets=" + list.join(), "");
  sets.forEach((s, i) => { s.from = i; if (s.screens) { s.saved = copies(s.screens); s.savedAll = { speed: s.speed, frames: s.frames, gloss: s.gloss }; } });
  applied = sets.length; ({ saved, savedAll } = sets[current]); tidy();
  toast("Applied. Restart the game to see it.");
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
