// Moving pictures: opens videos and GIFs, and lets the user choose a part of them on a time line. Both editors use it.
// The page has: IDS, active and parts() (the edited pictures by id, each with frames, seconds, source and clip), frames,
// speed, clock, live, ready, waking(), largest() (longest side and pixels of a picture), touch()
// (called after a change) and inUse() (sources still needed).

/* ---------- reading ---------- */
const READERS = 2, LONGEST = 10, SHORTEST = .2; // seconds; 10 is the slowest speed
const isVideo = f => f.type.startsWith("video/") || /\.(mp4|m4v|mov|webm|mkv)$/i.test(f.name);
async function shrink(img, max) { // large originals would use too much memory
  const w = img.videoWidth || img.displayWidth || img.width, h = img.videoHeight || img.displayHeight || img.height, [side, pixels] = max ? [max, Infinity] : largest(), k = Math.min(1, side / Math.max(w, h), Math.sqrt(pixels / (w * h)));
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
function alike(a, b) {
  const g = new OffscreenCanvas(32, 32).getContext("2d", { willReadFrequently: true }), px = img => { g.drawImage(img, 0, 0, 32, 32); return g.getImageData(0, 0, 32, 32).data; };
  const x = px(a), y = px(b); return x.reduce((n, v, i) => n + Math.abs(v - y[i]), 0) / x.length < 3;
}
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
  const seek = async (v, t, max) => { await until(v, "seeked", () => { v.currentTime = Math.min(t, duration); }); return shrink(v, max); };
  const at = inTurn((t, max) => seek(v, t, max));
  let mp4 = await openMp4(file, v.videoWidth, v.videoHeight).catch(() => null);
  // Finding one picture takes long, so other kinds of files are read in two places at once.
  async function many(times, each, on, max, rough) {
    if (mp4 && !mp4.sure) { // some graphics cards may give wrong pictures, so one is compared first
      const t = Math.min(times[times.length >> 1], duration), a = await at(t, 64); let b = null;
      try { await decodeMp4(file, mp4, [t], (_, img) => { b = img; }, () => true, 64); } catch { /* the slow way then */ }
      if (b && alike(a, b)) mp4.sure = true; else mp4 = null;
      if (!on()) return;
    }
    if (mp4) return decodeMp4(file, mp4, times, each, on, max, rough);
    let next = 0;
    await Promise.all(Array.from({ length: Math.min(READERS, times.length) }, async () => {
      const p = document.createElement("video"); p.muted = true; p.preload = "auto";
      try {
        await until(p, "loadeddata", () => { p.src = url; });
        while (next < times.length && on()) { const i = next++; each(i, await seek(p, times[i], max)); }
      } catch (e) { next = times.length; throw e; } finally { p.removeAttribute("src"); p.load(); }
    }));
  }
  return { kind: "video", duration, longest: Math.min(LONGEST, duration), first: 3, at, many, close };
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
  const index = t => { const i = ends.findIndex(e => e > t); return i < 0 ? ends.length - 1 : i; };
  const at = inTurn(async (t, max) => {
    const { image } = await d.decode({ frameIndex: index(t) });
    try { return await shrink(image, max); } finally { image.close(); }
  });
  return { kind: "GIF", duration: total, longest: total, first: total, at, index, close: () => d.close() };
}
// The pictures of one part, at even steps. Gives up when `wanted` says so.
async function take(source, clip, wanted = () => true, count = frames) {
  const list = [], times = Array.from({ length: count }, (_, f) => clip.start + (f + .5) * clip.length / count); let read = 0;
  const each = (f, img) => {
    list[f] = img; if (!wanted()) return;
    const done = Math.round(++read / count * 100) + "%";
    if (busy) $("open").textContent = `Reading… ${done}`; else if (waking()) $("info").textContent = `Opening your file again… ${done}`; else if (jobs[active]) $("picked").textContent = `Updating… ${done}`;
  };
  if (source.many) try { await source.many(times, each, wanted); } catch (e) { if (!wanted()) return null; read = 0; list.length = 0; } // one by one instead
  for (let f = 0; f < count && wanted(); f++) if (!list[f]) {
    const same = f && source.index?.(times[f]) === source.index?.(times[f - 1]) && source.index; // a slow GIF shows one picture for long
    each(f, same ? list[f - 1] : await source.at(times[f]));
  }
  return wanted() ? list : null;
}
const sources = new Set();
function tidy() { // closes files nothing uses any more
  const used = new Set([...inUse(), ...Object.values(jobs).map(j => j.source)]);
  for (const s of sources) if (!used.has(s)) { sources.delete(s); s.close(); }
}
async function openFile(file) { // null for a still picture
  const source = isVideo(file) ? await openVideo(file) : await openGif(file);
  if (!source) return null;
  sources.add(source);
  source.span = source.duration > 20 && source.kind === "video" ? 15 : source.duration; source.view = 0;
  return source;
}
const films = source => { film(source, "strip"); if (source.span < source.duration) film(source, "whole"); };
const natural = s => Math.min(6, Math.max(.1, Math.round(100 / s.seconds) / 100));

/* ---------- choosing a part ---------- */
const STEP = 28; // ms; 30 new pictures a second at most, because the glass is drawn again for each
const watched = () => top.document.hasFocus(); // the preview rests while another window, such as the game, is used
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
    const on = () => source[key + "Job"] === job, times = Array.from({ length: n }, (_, i) => from + (i + .5) * length / n);
    const put = (i, img, again) => { // again: other places show it too
      if (!on()) return;
      const w = c.width / n, k = Math.max(w / img.width, c.height / img.height);
      g.save(); g.beginPath(); g.rect(i * w, 0, w + 1, c.height); g.clip();
      g.drawImage(img, i * w + (w - img.width * k) / 2, (c.height - img.height * k) / 2, img.width * k, img.height * k);
      g.restore(); if (!again) img.close(); showFilm();
    };
    if (source.many) await source.many(times, put, on, 240, key === "whole");
    else for (let i = 0; i < n && on(); i++) put(i, await source.at(times[i], 240));
  } catch { /* the file was closed */ }
}
function showFilm() {
  const s = parts()[active].source; if (!s) return;
  for (const key of ["strip", "whole"]) {
    const g = $(key).getContext("2d"); g.clearRect(0, 0, 928, 112);
    if (s[key]) g.drawImage(s[key], 0, 0);
  }
}
const stretch = (el, from, to) => { el.style.left = from * 100 + "%"; el.style.width = (to - from) * 100 + "%"; };
let filmOf = null;
function showClip() {
  const s = parts()[active], c = drafts[active] || s.clip, src = s.source;
  $("clip").hidden = !src; if (!src) { filmOf = null; return; }
  if (filmOf !== src) { filmOf = src; showFilm(); }
  const a = (c.start - src.view) / src.span, b = (c.start + c.length - src.view) / src.span;
  stretch($("part"), a, b); stretch($("dimLeft"), 0, clamp(a, 0, 1)); stretch($("dimRight"), clamp(b, 0, 1), 1);
  $("wholeBox").hidden = src.span >= src.duration;
  $("how").textContent = "Drag the ends to trim, or the middle to move." + ($("wholeBox").hidden ? "" : " Click the small strip to jump anywhere in the video.");
  stretch($("spot"), c.start / src.duration, (c.start + c.length) / src.duration);
  $("range").textContent = `${time(c.start)} – ${time(c.start + c.length)}`;
  $("picked").textContent = jobs[active] ? "Updating…" : `${c.length.toFixed(1)} s of ${time(src.duration)}` + (c.length > src.longest - .05 && src.longest < src.duration ? " (longest)" : "");
  for (const [part, value] of [["start", c.start], ["end", c.start + c.length], ["move", c.start]]) {
    const e = document.querySelector(`#part [data-part=${part}]`);
    e.setAttribute("aria-valuemin", 0); e.setAttribute("aria-valuemax", src.duration.toFixed(1)); e.setAttribute("aria-valuenow", value.toFixed(1)); e.setAttribute("aria-valuetext", time(value));
  }
}
function playhead() {
  const s = ready && parts()[active];
  $("head").hidden = !s?.source || !!drafts[active];
  const left = Math.round(clock * 100) + "%"; // every step makes the glass around it draw again
  if (!$("head").hidden && $("head").style.left !== left) $("head").style.left = left;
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
    const w = wanted, src = parts()[w.id].source; wanted = null;
    try { const img = src && await src.at(clamp(w.t, 0, src.duration - .01)); if (img && drafts[w.id]) live = { id: w.id, img }; } catch { /* the file was closed */ }
  }
  looking = false;
}
function draft(id, clip, part) {
  delete jobs[id]; drafts[id] = clip;
  look(id, part === "end" ? clip.start + clip.length - .02 : clip.start); sync();
}
async function use(id) { // reads the pictures of the chosen part
  const clip = drafts[id], old = parts()[id], src = old.source; if (!clip) return;
  if (src.span < src.duration && (clip.start < src.view + 1 || clip.start + clip.length > src.view + src.span - 1 || src.stale)) {
    const view = clamp(clip.start + clip.length / 2 - src.span / 2, 0, src.duration - src.span);
    if (view !== src.view || src.stale) { src.view = view; src.stale = false; film(src, "strip"); showFilm(); }
  }
  if (clip.start === old.clip.start && clip.length === old.clip.length) { stop(id); sync(); return; }
  const job = jobs[id] = {}, follow = speed === natural(old); sync();
  try {
    const list = await take(src, clip, () => jobs[id] === job);
    if (!list) return;
    parts()[id] = { ...parts()[id], img: list[0], frames: list, seconds: clip.length, clip }; touch();
    if (follow) speed = natural(parts()[id]);
    if (id === active) clock = 0;
  } catch { if (jobs[id] === job) toast("This part cannot be read. Please choose another one.", true); }
  if (jobs[id] === job) { stop(id); sync(); }
}
let trim = null, later;
function grab(e, whole) {
  const s = parts()[active]; if (busy || !s.source || e.button) return;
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
  const d = { ArrowLeft: -1, ArrowRight: 1 }[e.key], part = e.target.dataset.part, id = active, s = parts()[id];
  if (!d || !part || !s.source || busy) return;
  e.preventDefault();
  const c = drafts[id] || s.clip, step = d * (e.shiftKey ? 1 : .1);
  draft(id, moved(s.source, c, part, (part === "end" ? c.start + c.length : c.start) + step, true), part);
  clearTimeout(later); later = setTimeout(use, 350, id);
};

