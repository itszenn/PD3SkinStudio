const W = 324, H = 1024;            // texture area of one side
const EDGE = 668;                   // where the picture ends, seam included
const NAMES = { front: "Front", back: "Back" }, TABS = ["front", "back", "size"];
const PLAIN = { width: 1, thickness: 1, flat: 0 }, CLEAR = { width: 1.3, thickness: .7, flat: .5 };
const LENGTH = { worn: 100, world: 110, fp: 100 }; // original length in cm
const crop = $("crop").getContext("2d"), atlas = new OffscreenCanvas(1024, 1024), ag = atlas.getContext("2d");
// A set is a front and a back. `from` is its number in the mod, or null for a new one.
// It is a film when one of them has several frames. unread: a film of the mod whose pages were not read yet.
let sets = [], current = 0, applied = 1, recipes = new Map(); // recipes: by the print of a set
const IDS = Object.keys(NAMES), PAGE = 672, PAGES = 8; // part of the texture that is on a page of a film, pages sent at once
const START = 128; // frames of a new film
let speed = 1, frames = START, clock = 0, playing = true, live = null, ready = false; // of the open set
const parts = () => faces, largest = () => [1920, 1e8 / frames]; // for film.js; many large frames would use too much memory
const inUse = () => sets.flatMap(s => [s.faces, s.saved]).flatMap(f => IDS.map(id => f[id]?.source));
let faces = {}, saved = {}, active = "front", tab = "front", sizes = {}, shape = { ...PLAIN }, rigid = false, rigidWorn = false, random = false, randomWorn = false, shown = "worn", pending = false, modState = {};

const widened = () => modState.shape && Math.abs(shape.width - modState.shape.width) > .001;
const reshaped = () => Object.keys(shape).some(k => Math.abs(shape[k] - modState.shape[k]) > .001);
const isFilm = s => !!s && (s.unread || IDS.some(id => s.faces[id].frames.length > 1));
const stash = () => { if (sets[current]) Object.assign(sets[current], { speed, frames }); };
const paced = s => isFilm(s) && s.speed !== s.savedSpeed; // only its speed is new
const rearranged = () => { stash(); return sets.length !== applied || sets.some((s, i) => s.from !== i || s.dirty || paced(s)); };
const resized = () => reshaped() || rigid !== !!modState.rigid || rigidWorn !== !!modState.rigidWorn || random !== !!modState.random || randomWorn !== !!modState.randomWorn || Object.keys(sizes).some(k => Math.abs(sizes[k] - modState.scales[k]) > .001);

/* ---------- drawing a side ---------- */
// zoom 1 fills the side; x and y are in texture pixels.
// A wider pillow has a larger VW, so the picture shows more instead of being stretched.
let VW = W;
function coverScale(f) {
  const a = f.rot * Math.PI / 180, c = Math.abs(Math.cos(a)), s = Math.abs(Math.sin(a));
  return Math.max((VW * c + H * s) / f.img.width, (VW * s + H * c) / f.img.height);
}
function containZoom(f) {
  const a = f.rot * Math.PI / 180, c = Math.abs(Math.cos(a)), s = Math.abs(Math.sin(a)), { width: w, height: h } = f.img;
  return Math.min(VW / (w * c + h * s), H / (w * s + h * c)) / coverScale(f);
}
// A picture that was not moved by hand keeps its top edge in view.
function place(f) {
  if (f.auto) { f.x = 0; f.y = Math.max(0, (f.img.height * coverScale(f) - H) / 2); }
}
const now = () => Math.floor(clock * frames) % frames;
function paint(g, f, n = now(), count = frames) {
  place(f);
  const img = f.frames[Math.floor(n * f.frames.length / count)] || f.img; // spread over all frames
  g.save();
  g.beginPath(); g.rect(0, 0, VW, H); g.clip();
  g.fillStyle = f.bg; g.fillRect(0, 0, VW, H);
  g.imageSmoothingQuality = "high";
  g.translate(VW / 2 + f.x, H / 2 + f.y); g.rotate(f.rot * Math.PI / 180);
  const k = coverScale(f) * f.zoom; g.scale(f.flip ? -k : k, k);
  if (f.light !== 1) g.filter = `brightness(${f.light})`;
  g.drawImage(img, -img.width / 2, -img.height / 2);
  g.restore();
}
// While a part is being chosen, the picture under the pointer is shown.
const shownFace = side => live?.id === side ? { ...faces[side], img: live.img, frames: [live.img] } : faces[side];
function compose(n, count) {
  const front = shownFace("front"), back = shownFace("back");
  ag.fillStyle = back.bg; ag.fillRect(0, 0, 1024, 1024);
  ag.save(); ag.translate(2 * W, H); ag.rotate(Math.PI); ag.scale(W / VW, 1); paint(ag, back, n, count); ag.restore();
  ag.save(); ag.scale(W / VW, 1); paint(ag, front, n, count); ag.restore();
  ag.imageSmoothingEnabled = false; // stretch the last column over the seam
  ag.drawImage(atlas, 2 * W - 1, 0, 1, H, 2 * W, 0, EDGE - 2 * W, H);
  ag.imageSmoothingEnabled = true;
}
function average(img) {
  const c = new OffscreenCanvas(1, 1), g = c.getContext("2d");
  g.imageSmoothingQuality = "high"; g.drawImage(img, 0, 0, 1, 1);
  return "#" + [...g.getImageData(0, 0, 1, 1).data].slice(0, 3).map(v => Math.round(v * .6).toString(16).padStart(2, "0")).join("");
}
// source: the opened video or GIF; clip: the part of it that is used, in seconds
const makeFace = img => ({ img, frames: [img], seconds: 0, source: null, clip: null, x: 0, y: 0, zoom: 1, rot: 0, flip: false, auto: true, bg: average(img), light: 1, origin: null });
const LOOK = ["x", "y", "zoom", "rot", "flip", "auto", "bg", "light"];

function render() {
  if (pending || !faces.front) return;
  pending = true;
  requestAnimationFrame(() => { pending = false; if (faces.front) { sync(); layout(); draw(); thumb(current); } });
}
function draw() {
  if (tab === "size") { const w = VW; VW = W; compose(); Pillow.texture(atlas, 1); VW = w; }
  paint(crop, shownFace(active)); compose(); Pillow.texture(atlas);
}
let before = 0, drawn = null;
function loop(t) {
  if (t - before >= STEP) {
    if (playing && isFilm(sets[current]) && watched()) clock = (clock + Math.min(t - before, 100) / 1000 * speed) % 1; // speed 1 is one loop a second
    before = t; playhead();
  }
  const picture = live?.img || now();
  if (faces.front && picture !== drawn && !pending) { drawn = picture; draw(); }
  requestAnimationFrame(loop);
}
function layout() { // gives the edit area the real proportions of the pillow
  const c = $("crop"), box = document.querySelector(".work"), w = Math.round(VW);
  if (c.width !== w) c.width = w;
  if (!box.clientHeight) return;
  const h = Math.min(box.clientHeight, 640, 206 * H / w);
  c.style.height = h + "px"; c.style.width = h * w / H + "px";
}
/* ---------- picture sets ---------- */
function thumb(i) {
  const c = $("setList").children[i]?.firstElementChild;
  if (!c) return;
  const g = c.getContext("2d"), s = new OffscreenCanvas(Math.round(VW), H), w = c.width / 2;
  g.imageSmoothingQuality = "high";
  IDS.forEach((id, k) => { paint(s.getContext("2d"), sets[i].faces[id], 0); g.drawImage(s, 0, 0, s.width, Math.min(H, s.width * c.height / w), k * w, 0, w, c.height); }); // front, back
}
function listSets() {
  const x = $("setList").scrollLeft;
  $("setList").replaceChildren(...sets.map((s, i) => {
    const b = document.createElement("button"), c = document.createElement("canvas"), n = document.createElement("span");
    c.width = 84; c.height = 100; n.textContent = i + 1; b.append(c, n);
    b.setAttribute("aria-label", `Set ${i + 1}`); b.setAttribute("aria-pressed", i === current); b.onclick = () => showSet(i);
    return b;
  }));
  sets.forEach((s, i) => thumb(i));
  $("setList").scrollLeft = x; reveal(current);
}
function showSet(i) {
  const old = sets[current], s = sets[i];
  if (old && old !== s) { if (ready) stash(); rest(old); }
  for (const id of IDS) stop(id);
  current = i; ({ faces, saved, speed, frames } = s); ready = true; clock = 0; live = filmOf = null;
  wake(s); listSets(); select(tab); tidy();
}
// Films take much memory, and those in the mod can be read again.
function rest(s) {
  if (!isFilm(s) || s.from === null || s.dirty || s.waking || IDS.some(id => s.faces[id].source && !recipes.get(s.print)?.[id])) return;
  for (const f of [...Object.values(s.faces), ...Object.values(s.saved)]) { f.frames = [f.img]; f.source = null; }
  s.unread = true; s.recipe = recipes.get(s.print) || null;
}
// Opens the files a set from the mod was made of, so it can be adjusted without loss. It looks the same.
function wake(s) {
  return s.waking ||= (s.recipe || s.unread) && (async () => {
    const lost = [], done = new Map(); // both sides can use the same part of a file
    for (const side of IDS) {
      const r = s.recipe?.[side]; if (!r) { lost.push(side); continue; }
      try {
        const key = r.id + JSON.stringify(r.clip || null);
        if (!done.has(key)) done.set(key, await original(r, s.frames));
        const face = { ...makeFace(done.get(key).frames[0]), ...done.get(key), ...Object.fromEntries(LOOK.map(k => [k, r[k]])) };
        s.faces[side] = face; s.saved[side] = { ...face };
      } catch { lost.push(side); toast(`The original picture of set ${sets.indexOf(s) + 1} could not be opened. Please add it again.`, true); }
    }
    try { if (s.unread && lost.length) await readFilm(s, lost); s.unread = false; } catch (e) { toast(e.message, true); }
    s.recipe = s.waking = null;
    if (sets[current] === s) { if (s.faces[active].source) showFilm(); drawn = null; render(); wall(); }
  })();
}
async function original(r, count) {
  if (!r.clip) return { frames: [await decode(await Originals.file(r.id))], origin: { id: r.id } };
  let source = [...sources].find(x => x.origin?.id === r.id);
  if (!source) {
    source = await openFile(await Originals.file(r.id)); source.origin = { id: r.id };
    source.view = clamp(r.clip.start + r.clip.length / 2 - source.span / 2, 0, source.duration - source.span);
  }
  const frames = await take(source, r.clip, undefined, count);
  if (!source.strip) films(source);
  return { frames, seconds: r.clip.length, source, clip: r.clip, origin: source.origin };
}
// Gets the sides of a film from the mod itself.
async function readFilm(s, sides) {
  const lists = Object.fromEntries(sides.map(id => [id, []])), at = { front: 0, back: W };
  for (let n = 0; n < s.frames; n += PAGES) {
    const sheet = await createImageBitmap(await api(`pages?n=${s.from}&from=${n}&to=${n + PAGES}`)), count = Math.min(PAGES, s.frames - n), w = sheet.width / count;
    for (let k = 0; k < count; k++) for (const id of sides) lists[id].push(side(sheet, k * w + at[id] * w / PAGE, W * w / PAGE, id === "back"));
    sheet.close();
    if (sets[current] === s) $("info").textContent = `Reading the film… ${Math.round((n + count) / s.frames * 100)}%`;
  }
  for (const id of sides) { s.faces[id] = { ...makeFace(lists[id][0]), frames: lists[id] }; s.saved[id] = { ...s.faces[id] }; }
}
// One side of a pillow texture as a picture.
function side(tex, x, width, turn) {
  const w = Math.round(W * modState.shape.width), c = new OffscreenCanvas(w, H), g = c.getContext("2d");
  if (turn) { g.translate(w, H); g.rotate(Math.PI); }
  g.drawImage(tex, x, 0, width, H, 0, 0, w, H); return c;
}
const waking = () => !!sets[current]?.waking; // for a moment only
const touch = () => { sets[current].dirty = true; };
const remember = s => { s.saved.front = { ...s.faces.front }; s.saved.back = { ...s.faces.back }; s.dirty = false; s.savedSpeed = s.speed; };
function plainSet() {
  const face = () => { const c = new OffscreenCanvas(W, H), g = c.getContext("2d"); g.fillStyle = "#e8e3da"; g.fillRect(0, 0, W, H); return { ...makeFace(c), bg: "#e8e3da" }; };
  const s = { faces: { front: face(), back: face() }, saved: {}, from: null, speed: 1, frames: START };
  remember(s); s.dirty = true; return s;
}
const canRandom = () => typeof modState.random === "boolean"; // UE4SS is there
addEventListener("resize", () => { if (faces.front) render(); });
let wallTimer;
function wall() { // the backdrop is made from the side being edited
  clearTimeout(wallTimer);
  wallTimer = setTimeout(async () => {
    if (!faces[active]) return;
    const s = new OffscreenCanvas(Math.round(VW), H), c = new OffscreenCanvas(480, 300), g = c.getContext("2d");
    paint(s.getContext("2d"), faces[active]);
    g.drawImage(s, 0, 60, VW, 620, 0, 0, 480, 300);
    const url = URL.createObjectURL(await c.convertToBlob()), old = $("wall").dataset.url;
    $("wall").style.backgroundImage = `radial-gradient(at 18% 22%, rgb(255 255 255 / .28), transparent 45%), radial-gradient(at 75% 85%, rgb(0 0 0 / .5), transparent 60%), url(${url})`; $("wall").dataset.url = url;
    if (old) setTimeout(() => URL.revokeObjectURL(old), 500);
  }, 160);
}
function sync() {
  const f = faces[active], ok = !!f;
  for (const b of document.querySelectorAll("button, input")) if (b.id !== "file" && !b.closest("dialog")) b.disabled = busy || (!ok && !b.closest("header, #setup"));
  $("reset-all").disabled = busy || modState.isDefault !== false || !modState.canReset;
  $("apply").disabled = busy || !ok || cutting() || !(rearranged() || resized());
  if (!ok) return;
  const film = isFilm(sets[current]), lost = film && !waking() && !f.source && f.frames.length > 1;
  for (const b of $("setList").children) b.disabled = busy || cutting();
  $("film").hidden = !film; showClip();
  $("speed").value = speed; $("speedOut").textContent = speed.toFixed(2); $("frames").value = frames;
  $("speed").disabled = busy || waking(); $("frames").disabled = $("copy").disabled = busy || waking() || cutting(); $("match").disabled = busy || waking() || cutting() || !f.seconds;
  $("play").textContent = playing ? "Pause preview" : "Play preview"; $("play").setAttribute("aria-pressed", playing);
  $("master").hidden = modState.master !== false || !sets.some(isFilm);
  $("lower").hidden = tab === "size" || !film && $("master").hidden;
  if (!waking()) $("info").textContent = f.seconds ? `${f.seconds.toFixed(1)} seconds of ${f.source.kind}, split into ${frames} frames.` + (frames / f.seconds < 8 ? " Choose more frames or a shorter part for smoother motion." : "")
    : lost ? "This is what the mod shows now." : `${NAMES[active]} is a still picture.`;
  const slide = (id, v) => { const e = $(id); e.value = v; e.style.setProperty("--p", (e.value - e.min) / (e.max - e.min) * 100 + "%"); };
  slide("speed", speed); slide("zoom", Math.log(f.zoom)); slide("rot", f.rot); slide("light", f.light); $("lightOut").textContent = Math.round(f.light * 100) + "%";
  $("zoomOut").textContent = Math.round(f.zoom * 100) + "%"; $("rotOut").textContent = f.rot + "°";
  for (const k in LENGTH) {
    const v = sizes[k] ?? 1; slide(k, v); $(k).disabled = busy || !(k in sizes);
    $(k + "Out").textContent = `${Math.round(v * 100)}%, about ${Math.round(LENGTH[k] * v)} cm`;
  }
  for (const k in shape) { slide(k, shape[k]); $(k).disabled = busy || !Object.keys(sizes).length; }
  $("widthOut").textContent = `${Math.round(shape.width * 100)}%`; $("thicknessOut").textContent = `${Math.round(shape.thickness * 100)}%`; $("flatOut").textContent = `${Math.round(shape.flat * 100)}%`;
  $("rigid").checked = rigid; $("rigid").disabled = busy || !("world" in sizes);
  $("rigidWorn").checked = rigidWorn; $("rigidWorn").disabled = busy || !("worn" in sizes);
  for (const [id, on] of [["random", random], ["randomWorn", randomWorn]]) {
    $(id).checked = on; $(id).disabled = busy || !canRandom();
    $(id + "Row").title = canRandom() ? "" : "Needs UE4SS in the game folder.";
  }
  $("preset").disabled = $("width").disabled;
  $("sizeReset").disabled = busy || !(Object.values(sizes).some(v => v !== 1) || Object.keys(PLAIN).some(k => shape[k] !== PLAIN[k]) || rigid || rigidWorn || random || randomWorn);
  $("addSet").disabled = busy || cutting() || !canRandom() || sets.length >= modState.most;
  $("addSet").title = !canRandom() ? "Needs UE4SS in the game folder." : sets.length >= modState.most ? `Up to ${modState.most} sets` : "Add a picture set";
  $("removeSet").disabled = busy || cutting() || sets.length < 2;
  $("setHint").textContent = sets.length > 1 ? "New bags show the sets in order, then start again at set 1. Your own first-person view shows set 1."
    : canRandom() ? "Press + to add more pictures. New bags then show the sets in order." : "More picture sets need UE4SS in the game folder.";
  $("bg").value = f.bg; $("flip").setAttribute("aria-pressed", f.flip);
  $("copy").textContent = active === "front" ? "Copy to back" : "Copy to front"; $("copy").title = "Use this picture on the other side too.";
}
function edit(change) {
  if (!faces[active] || busy || waking()) return;
  if (!("auto" in change) && ["x", "y", "zoom", "rot"].some(k => k in change)) change.auto = false;
  Object.assign(faces[active], change); touch(); render(); wall();
}
Pillow.onpick(side => { if (faces[side]) select(side); });
function select(name) {
  tab = name; if (name !== "size") active = name;
  for (const n of TABS) {
    const t = $("tab-" + n), on = n === name; t.setAttribute("aria-selected", on); t.tabIndex = on ? 0 : -1;
    document.body.classList.toggle(n, on);
  }
  document.querySelector(".work").hidden = $("sets").hidden = name === "size"; document.querySelector(".sizes").hidden = name !== "size";
  $("capOld").textContent = name === "size" ? "Original" : "Front"; $("capNew").textContent = name === "size" ? "Changed" : "Back";
  Pillow.compare(name === "size" ? sizes[shown] ?? 1 : null);
  Pillow.face(); sync(); render(); wall();
}

/* ---------- loading ---------- */
async function loadMod(state) {
  modState = state;
  $("folderName").textContent = state.folder ? last(state.folder) : ""; $("folder").title = state.folder || "Choose the mod folder";
  setup(state); $("loader").hidden = state.loader !== false;
  faces = {}; sets = []; current = 0; ready = false; live = null; for (const id of IDS) stop(id); applied = state.pictures; sizes = { ...modState.scales }; rigid = !!modState.rigid; rigidWorn = !!modState.rigidWorn; random = !!modState.random; randomWorn = !!modState.randomWorn;
  $("setList").replaceChildren();
  sync();
  if (state.missing) return;
  Pillow.load(await api("mesh"));
  recipes = await Originals.recall();
  const textures = await Promise.all(Array.from({ length: applied }, async (_, n) => createImageBitmap(await api(state.films[n] ? `pages?n=${n}&from=0&to=1` : "texture?n=" + n))));
  setShape(modState.shape);
  sets = textures.map((tex, from) => {
    const film = state.films[from], print = state.prints[from], w = film ? W * tex.width / PAGE : W;
    const s = { faces: { front: makeFace(side(tex, 0, w)), back: makeFace(side(tex, w, w, true)) }, saved: {}, from, print, recipe: recipes.get(print) || null,
      unread: !!film, speed: film?.speed ?? 1, frames: film?.frames ?? START };
    remember(s); return s;
  });
  showSet(0);
}
async function decode(file) {
  const img = await createImageBitmap(file), max = 4096, k = max / Math.max(img.width, img.height);
  return k < 1 ? createImageBitmap(img, { resizeWidth: Math.max(1, Math.round(img.width * k)), resizeHeight: Math.max(1, Math.round(img.height * k)), resizeQuality: "high" }) : img;
}
async function put(file) {
  if (!file || !faces.front || waking()) return;
  await task($("open"), "Reading…", async () => {
    const id = active, was = isFilm(sets[current]);
    let face;
    try {
      const source = await openFile(file), from = origin(file);
      if (source) {
        source.origin = from;
        const clip = { start: 0, length: Math.min(source.first, source.duration) }, list = await take(source, clip);
        face = { ...makeFace(list[0]), frames: list, seconds: clip.length, source, clip };
      } else face = makeFace(await decode(file));
      face.origin = from;
    } catch {
      tidy();
      throw new Error(isVideo(file) ? "This video cannot be opened. Please use an MP4 (H.264) or WebM video." : "This file cannot be opened. Please use a PNG, JPG, GIF or WebP picture, or an MP4 or WebM video.");
    }
    stop(id); faces[id] = face; clock = 0; drawn = null; touch(); tidy();
    if (face.source) {
      // The speed is shared, so it only follows this file when the other side does not need it.
      if (!was || !IDS.some(k => k !== id && faces[k].seconds)) speed = natural(face);
      films(face.source);
    }
    select(active);
  });
}

/* ---------- controls ---------- */
$("open").onclick = () => $("file").click();
$("file").onchange = e => { put(e.target.files[0]); e.target.value = ""; };
for (const n of TABS) {
  $("tab-" + n).onclick = () => select(n);
  $("tab-" + n).onkeydown = e => { if (/^Arrow(Left|Right)$/.test(e.key)) { const o = TABS[(TABS.indexOf(n) + (e.key === "ArrowRight" ? 1 : 2)) % 3]; select(o); $("tab-" + o).focus(); } };
}
$("zoom").oninput = e => edit({ zoom: Math.exp(+e.target.value) });
$("rot").oninput = e => edit({ rot: +e.target.value });
$("light").oninput = e => edit({ light: +e.target.value });
$("cover").onclick = () => edit({ zoom: 1, x: 0, y: 0, auto: faces[active].rot === 0 });
$("contain").onclick = () => edit({ zoom: containZoom(faces[active]), x: 0, y: 0 });
$("turn").onclick = () => edit({ rot: (faces[active].rot + 270) % 360 - 180 });
$("flip").onclick = () => edit({ flip: !faces[active].flip });
$("bg").oninput = e => edit({ bg: e.target.value });
$("copy").onclick = () => {
  if (waking()) return;
  const to = active === "front" ? "back" : "front";
  faces[to] = { ...faces[active] }; touch(); render(); toast(`${NAMES[to]} now has the same picture.`);
};
for (const k in LENGTH) {
  $(k).oninput = e => { sizes[k] = +e.target.value; shown = k; Pillow.compare(sizes[k]); sync(); };
  $(k).onfocus = () => { shown = k; Pillow.compare(sizes[k] ?? 1); };
}
let meshBusy = false, meshNext = false;
async function reshape() { // only the last value counts while a slider moves
  if (meshBusy) { meshNext = true; return; }
  meshBusy = true;
  try { Pillow.mesh(await api("mesh?" + new URLSearchParams(shape))); } catch (e) { toast(e.message, true); }
  meshBusy = false; if (meshNext) { meshNext = false; reshape(); }
}
function setShape(next) { Object.assign(shape, next); VW = W * shape.width; reshape(); }
for (const k in PLAIN) $(k).oninput = e => { setShape({ [k]: +e.target.value }); render(); sync(); };
$("rigid").onchange = e => { rigid = e.target.checked; sync(); };
$("rigidWorn").onchange = e => { rigidWorn = e.target.checked; sync(); };
$("preset").onclick = () => { setShape(CLEAR); render(); sync(); };
$("random").onchange = e => { random = e.target.checked; sync(); };
$("randomWorn").onchange = e => { randomWorn = e.target.checked; sync(); };
$("sizeReset").onclick = () => { for (const k in sizes) sizes[k] = 1; rigid = rigidWorn = random = randomWorn = false; Pillow.compare(1); setShape(PLAIN); render(); sync(); };
$("reset").onclick = () => { if (busy || waking()) return; stop(active); edit({ ...saved[active] }); tidy(); };
$("play").onclick = () => { playing = !playing; sync(); };
$("speed").oninput = e => { speed = +e.target.value; sync(); };
$("match").onclick = () => { speed = natural(faces[active]); sync(); };
$("frames").onchange = e => {
  frames = +e.target.value;
  task($("open"), "Reading…", async () => { // split the films again, each one once
    const done = new Map();
    for (const id of IDS) {
      const f = faces[id]; if (!f.seconds) continue;
      if (!done.has(f.frames)) done.set(f.frames, await take(f.source, f.clip));
      faces[id] = { ...f, img: done.get(f.frames)[0], frames: done.get(f.frames) };
    }
    touch(); drawn = null; render();
  });
};

$("addSet").onclick = () => { sets.push(plainSet()); showSet(sets.length - 1); toast(`Set ${sets.length} added. Choose its pictures.`); };
$("removeSet").onclick = () => {
  const n = current + 1; sets.splice(current, 1); ready = false; showSet(Math.min(current, sets.length - 1)); toast(`Set ${n} removed. Apply to keep the change.`);
};

const pad = $("crop"); let drag = null;
pad.onpointerdown = e => { drag = e; pad.setPointerCapture(e.pointerId); };
pad.onpointermove = e => {
  if (!drag || !faces[active]) return;
  const k = VW / pad.clientWidth, f = faces[active];
  edit({ x: f.x + (e.clientX - drag.clientX) * k, y: f.y + (e.clientY - drag.clientY) * k }); drag = e;
};
pad.onpointerup = pad.onpointercancel = () => { drag = null; };
pad.addEventListener("wheel", e => {
  e.preventDefault(); if (!faces[active]) return;
  const f = faces[active], z = Math.min(6, Math.max(.25, f.zoom * Math.exp(-e.deltaY * .001))), b = pad.getBoundingClientRect();
  const mx = (e.clientX - b.left) / b.width * VW - VW / 2, my = (e.clientY - b.top) / b.height * H - H / 2, q = z / f.zoom;
  edit({ zoom: z, x: mx - (mx - f.x) * q, y: my - (my - f.y) * q });
}, { passive: false });
pad.onkeydown = e => {
  const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
  if (!d || !faces[active]) return;
  e.preventDefault(); const s = e.shiftKey ? 40 : 8, f = faces[active]; edit({ x: f.x + d[0] * s, y: f.y + d[1] * s });
};

let depth = 0;
const files = e => [...(e.dataTransfer?.types || [])].includes("Files");
addEventListener("dragenter", e => { if (files(e)) { depth++; $("drop").firstElementChild.textContent = `Drop on ${NAMES[active].toLowerCase()}`; $("drop").classList.add("on"); } });
addEventListener("dragleave", e => { if (files(e) && --depth <= 0) { depth = 0; $("drop").classList.remove("on"); } });
addEventListener("dragover", e => e.preventDefault());
addEventListener("drop", e => { e.preventDefault(); depth = 0; $("drop").classList.remove("on"); put(e.dataTransfer.files[0]); });
addEventListener("paste", e => { put([...e.clipboardData.files].find(f => f.type.startsWith("image/") || isVideo(f))); });

/* ---------- saving ---------- */
const NOTE = ["clip", ...LOOK];
const png = n => { compose(n); return atlas.convertToBlob({ type: "image/png" }); };
async function pictures() { // which pictures stay, and the new ones
  const list = [], blobs = [], all = widened(); let count = 0;
  for (const s of sets) {
    // An unchanged picture is not sent, so it is not compressed a second time.
    if (s.from !== null && !s.dirty && !all) { list.push(paced(s) ? `s${s.from}:${s.speed}` : "k" + s.from); continue; }
    await wake(s); faces = s.faces;
    if (isFilm(s)) { await sendFilm(s, count); list.push("f" + count++); if (s !== sets[current]) rest(s); continue; }
    const b = await png(); list.push("n" + b.size); blobs.push(b);
  }
  faces = sets[current].faces; compose(); drawn = null;
  return [list.join(), blobs.length ? new Blob(blobs) : ""];
}
async function sendFilm(s, n) {
  const { width } = await api(`film?n=${n}&frames=${s.frames}&speed=${s.speed}`, ""); let sent = null;
  for (let from = 0; from < s.frames; from += PAGES) {
    const count = Math.min(PAGES, s.frames - from), c = new OffscreenCanvas(width * count, H), g = c.getContext("2d");
    g.imageSmoothingQuality = "high";
    for (let k = 0; k < count; k++) { compose(from + k, s.frames); g.drawImage(atlas, 0, 0, PAGE, H, k * width, 0, width, H); }
    const px = raw(c); await sent; sent = api("page", px); sent.catch(() => {}); // the next ones are drawn meanwhile
    $("apply").textContent = `Applying… ${Math.round((from + count) / s.frames * 100)}%`;
  }
  await sent;
}
$("apply").onclick = e => task(e.target, "Applying…", async () => {
  await sets[current].waking; stash(); live = null;
  const [list, body] = await pictures();
  modState = await api("apply?" + new URLSearchParams({ ...sizes, ...shape, rigid: +rigid, rigidWorn: +rigidWorn, random: +random, randomWorn: +randomWorn, pictures: list }), body);
  sizes = { ...modState.scales };
  applied = sets.length;
  const notes = new Map(), blobs = new Map();
  sets.forEach((s, i) => {
    remember(s); s.from = i;
    const note = s.recipe || Object.fromEntries(IDS.map(id => [id, made(s.faces[id], NOTE)]));
    s.print = modState.prints[i];
    for (const f of Object.values(s.faces)) if (f.origin?.blob) blobs.set(f.origin.id, f.origin.blob);
    if (Object.values(note).some(Boolean)) notes.set(modState.prints[i], note);
  });
  recipes = notes;
  let kept = true; try { await Originals.keep(modState.folder, notes, blobs); } catch { kept = false; recipes = new Map(); }
  sets.forEach((s, i) => { if (i !== current) rest(s); }); tidy();
  toast(kept ? "Applied. Restart the game to see it." : NOT_KEPT, !kept);
});
$("export").onclick = e => task(e.target, "Saving…", async () => {
  const r = await api("export", await png(now())); if (r.saved) toast("Saved as PNG.");
});
$("reset-all").onclick = () => $("confirm").showModal();
$("confirm").onclose = () => {
  if ($("confirm").returnValue !== "yes") return;
  $("confirm").returnValue = "";
  task($("reset-all"), "Resetting…", async () => { await loadMod(await api("reset", "")); toast("Back to a plain pillow."); });
};
const choose = b => task(b, "Choosing…", async () => { const s = await api("folder", ""); if (!s.cancelled) await loadMod(s); });
$("folder").onclick = () => choose($("folder").lastElementChild);
$("pick").onclick = () => choose($("pick"));
$("search").onclick = () => task($("search"), "Searching…", async () => { const s = await api("search", ""); await loadMod(s); if (s.missing) toast("No pillow mod was found.", true); });
$("install").onclick = () => task($("install"), "Adding…", async () => { await loadMod(await api("install", "")); toast("Added. Now choose a picture."); });

sync();
api("state").then(loadMod).catch(e => toast(e.message, true)).finally(() => { sync(); requestAnimationFrame(loop); });
