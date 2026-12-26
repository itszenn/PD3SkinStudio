const W = 324, H = 1024;            // texture area of one side
const EDGE = 668;                   // where the picture ends, seam included
const NAMES = { front: "Front", back: "Back" }, TABS = ["front", "back", "size"];
const PLAIN = { width: 1, thickness: 1, flat: 0 }, CLEAR = { width: 1.3, thickness: .7, flat: .5 };
const LENGTH = { worn: 100, world: 110, fp: 100 }; // original length in cm
const crop = $("crop").getContext("2d"), atlas = new OffscreenCanvas(1024, 1024), ag = atlas.getContext("2d");
// A set is a front and a back. `from` is its number in the mod, or null for a new one.
let sets = [], current = 0, applied = 1;
let faces = {}, saved = {}, active = "front", tab = "front", sizes = {}, shape = { ...PLAIN }, rigid = false, rigidWorn = false, random = false, randomWorn = false, shown = "worn", pending = false, modState = {};

const widened = () => modState.shape && Math.abs(shape.width - modState.shape.width) > .001;
const reshaped = () => Object.keys(shape).some(k => Math.abs(shape[k] - modState.shape[k]) > .001);
const rearranged = () => sets.length !== applied || sets.some((s, i) => s.from !== i || s.dirty);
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
function paint(g, f) {
  place(f);
  g.save();
  g.beginPath(); g.rect(0, 0, VW, H); g.clip();
  g.fillStyle = f.bg; g.fillRect(0, 0, VW, H);
  g.imageSmoothingQuality = "high";
  g.translate(VW / 2 + f.x, H / 2 + f.y); g.rotate(f.rot * Math.PI / 180);
  const k = coverScale(f) * f.zoom; g.scale(f.flip ? -k : k, k);
  g.drawImage(f.img, -f.img.width / 2, -f.img.height / 2);
  g.restore();
}
function compose() {
  ag.fillStyle = faces.back.bg; ag.fillRect(0, 0, 1024, 1024);
  ag.save(); ag.translate(2 * W, H); ag.rotate(Math.PI); ag.scale(W / VW, 1); paint(ag, faces.back); ag.restore();
  ag.save(); ag.scale(W / VW, 1); paint(ag, faces.front); ag.restore();
  ag.imageSmoothingEnabled = false; // stretch the last column over the seam
  ag.drawImage(atlas, 2 * W - 1, 0, 1, H, 2 * W, 0, EDGE - 2 * W, H);
  ag.imageSmoothingEnabled = true;
}
function average(img) {
  const c = new OffscreenCanvas(1, 1), g = c.getContext("2d");
  g.imageSmoothingQuality = "high"; g.drawImage(img, 0, 0, 1, 1);
  return "#" + [...g.getImageData(0, 0, 1, 1).data].slice(0, 3).map(v => Math.round(v * .6).toString(16).padStart(2, "0")).join("");
}
const makeFace = img => ({ img, x: 0, y: 0, zoom: 1, rot: 0, flip: false, auto: true, bg: average(img) });

function render() {
  if (pending || !faces.front) return;
  pending = true;
  requestAnimationFrame(() => { pending = false;
    if (tab === "size") { const w = VW; VW = W; compose(); Pillow.texture(atlas, 1); VW = w; }
    layout(); paint(crop, faces[active]); compose(); Pillow.texture(atlas); thumb(current); sync();
  });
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
  const g = c.getContext("2d"), f = sets[i].faces.front, s = new OffscreenCanvas(Math.round(VW), H);
  paint(s.getContext("2d"), f); g.imageSmoothingQuality = "high";
  g.drawImage(s, 0, 0, s.width, s.width * c.height / c.width, 0, 0, c.width, c.height);
}
function listSets() {
  $("setList").replaceChildren(...sets.map((s, i) => {
    const b = document.createElement("button"), c = document.createElement("canvas"), n = document.createElement("span");
    c.width = 84; c.height = 100; n.textContent = i + 1; b.append(c, n);
    b.setAttribute("aria-label", `Set ${i + 1}`); b.setAttribute("aria-pressed", i === current); b.onclick = () => showSet(i);
    return b;
  }));
  sets.forEach((s, i) => thumb(i));
  $("setList").children[current]?.scrollIntoView({ block: "nearest", inline: "nearest" });
}
function showSet(i) {
  current = i; ({ faces, saved } = sets[i]);
  listSets(); select(tab);
}
const touch = () => { sets[current].dirty = true; };
const remember = s => { s.saved.front = { ...s.faces.front }; s.saved.back = { ...s.faces.back }; s.dirty = false; };
function plainSet() {
  const face = () => { const c = new OffscreenCanvas(W, H), g = c.getContext("2d"); g.fillStyle = "#e8e3da"; g.fillRect(0, 0, W, H); return { ...makeFace(c), bg: "#e8e3da" }; };
  const s = { faces: { front: face(), back: face() }, saved: {}, from: null };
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
  $("apply").disabled = busy || !ok || !(rearranged() || resized());
  if (!ok) return;
  const slide = (id, v) => { const e = $(id); e.value = v; e.style.setProperty("--p", (e.value - e.min) / (e.max - e.min) * 100 + "%"); };
  slide("zoom", Math.log(f.zoom)); slide("rot", f.rot);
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
  $("addSet").disabled = busy || !canRandom() || sets.length >= modState.most;
  $("addSet").title = !canRandom() ? "Needs UE4SS in the game folder." : sets.length >= modState.most ? `Up to ${modState.most} sets` : "Add a picture set";
  $("removeSet").disabled = busy || sets.length < 2;
  $("setHint").textContent = sets.length > 1 ? "New bags show the sets in order, then start again at set 1. Your own first-person view shows set 1."
    : canRandom() ? "Press + to add more pictures. New bags then show the sets in order." : "More picture sets need UE4SS in the game folder.";
  $("bg").value = f.bg; $("flip").setAttribute("aria-pressed", f.flip);
  $("copy").textContent = active === "front" ? "Use on back too" : "Use on front too";
}
function edit(change) {
  if (!faces[active] || busy) return;
  if (!("auto" in change) && ["x", "y", "zoom", "rot"].some(k => k in change)) change.auto = false;
  Object.assign(faces[active], change); touch(); render(); wall();
}
function select(name) {
  tab = name; if (name !== "size") active = name;
  for (const n of TABS) {
    const t = $("tab-" + n), on = n === name; t.setAttribute("aria-selected", on); t.tabIndex = on ? 0 : -1;
    document.body.classList.toggle(n, on);
  }
  document.querySelector(".work").hidden = $("sets").hidden = name === "size"; document.querySelector(".sizes").hidden = name !== "size";
  $("capOld").hidden = $("capNew").hidden = name !== "size";
  Pillow.compare(name === "size" ? sizes[shown] ?? 1 : null);
  Pillow.face(active); sync(); render(); wall();
}

/* ---------- loading ---------- */
async function loadMod(state) {
  modState = state;
  $("folderName").textContent = state.folder ? last(state.folder) : ""; $("folder").title = state.folder || "Choose the mod folder";
  setup(state); $("loader").hidden = state.loader !== false;
  faces = {}; sets = []; current = 0; applied = state.pictures; sizes = { ...modState.scales }; rigid = !!modState.rigid; rigidWorn = !!modState.rigidWorn; random = !!modState.random; randomWorn = !!modState.randomWorn;
  $("setList").replaceChildren();
  sync();
  if (state.missing) return;
  Pillow.load(await api("mesh"));
  const textures = await Promise.all(Array.from({ length: applied }, async (_, n) => createImageBitmap(await api("texture?n=" + n))));
  setShape(modState.shape);
  const cut = (tex, x, turn) => {
    const w = Math.round(VW), c = new OffscreenCanvas(w, H), g = c.getContext("2d");
    if (turn) { g.translate(w, H); g.rotate(Math.PI); }
    g.drawImage(tex, x, 0, W, H, 0, 0, w, H); return c;
  };
  sets = textures.map((tex, from) => {
    const s = { faces: { front: makeFace(cut(tex, 0)), back: makeFace(cut(tex, W, true)) }, saved: {}, from };
    remember(s); return s;
  });
  showSet(0);
}
async function openImage(file) {
  if (!file || busy || !faces.front) return;
  if (!file.type.startsWith("image/")) return toast("Only picture files can be used.", true);
  let img;
  try { img = await createImageBitmap(file); } catch { return toast("This picture cannot be opened. Please use a PNG, JPG or WebP file.", true); }
  const max = 4096, k = max / Math.max(img.width, img.height);
  if (k < 1) img = await createImageBitmap(img, { resizeWidth: Math.max(1, Math.round(img.width * k)), resizeHeight: Math.max(1, Math.round(img.height * k)), resizeQuality: "high" });
  faces[active] = makeFace(img); touch(); select(active);
}

/* ---------- controls ---------- */
$("open").onclick = () => $("file").click();
$("file").onchange = e => { openImage(e.target.files[0]); e.target.value = ""; };
for (const n of TABS) {
  $("tab-" + n).onclick = () => select(n);
  $("tab-" + n).onkeydown = e => { if (/^Arrow(Left|Right)$/.test(e.key)) { const o = TABS[(TABS.indexOf(n) + (e.key === "ArrowRight" ? 1 : 2)) % 3]; select(o); $("tab-" + o).focus(); } };
}
$("zoom").oninput = e => edit({ zoom: Math.exp(+e.target.value) });
$("rot").oninput = e => edit({ rot: +e.target.value });
$("cover").onclick = () => edit({ zoom: 1, x: 0, y: 0, auto: faces[active].rot === 0 });
$("contain").onclick = () => edit({ zoom: containZoom(faces[active]), x: 0, y: 0 });
$("turn").onclick = () => edit({ rot: (faces[active].rot + 270) % 360 - 180 });
$("flip").onclick = () => edit({ flip: !faces[active].flip });
$("bg").oninput = e => edit({ bg: e.target.value });
$("copy").onclick = () => {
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
$("reset").onclick = () => edit({ ...saved[active] });

$("addSet").onclick = () => { sets.push(plainSet()); showSet(sets.length - 1); toast(`Set ${sets.length} added. Choose its pictures.`); };
$("removeSet").onclick = () => {
  const n = current + 1; sets.splice(current, 1); showSet(Math.min(current, sets.length - 1)); toast(`Set ${n} removed. Apply to keep the change.`);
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
addEventListener("drop", e => { e.preventDefault(); depth = 0; $("drop").classList.remove("on"); openImage(e.dataTransfer.files[0]); });
addEventListener("paste", e => { const f = [...e.clipboardData.files][0]; if (f) openImage(f); });

/* ---------- saving ---------- */
const png = () => { compose(); return atlas.convertToBlob({ type: "image/png" }); };
async function pictures() { // which pictures stay, and the new ones
  const list = [], blobs = [], all = widened();
  for (const s of sets) {
    // An unchanged picture is not sent, so it is not compressed a second time.
    if (s.from !== null && !s.dirty && !all) { list.push("k" + s.from); continue; }
    faces = s.faces; const b = await png(); list.push("n" + b.size); blobs.push(b);
  }
  faces = sets[current].faces; compose();
  return [list.join(), blobs.length ? new Blob(blobs) : ""];
}
$("apply").onclick = e => task(e.target, "Applying…", async () => {
  const [list, body] = await pictures();
  modState = await api("apply?" + new URLSearchParams({ ...sizes, ...shape, rigid: +rigid, rigidWorn: +rigidWorn, random: +random, randomWorn: +randomWorn, pictures: list }), body);
  sizes = { ...modState.scales };
  applied = sets.length; sets.forEach((s, i) => { remember(s); s.from = i; });
  toast("Applied. Restart the game to see it.");
});
$("export").onclick = e => task(e.target, "Saving…", async () => {
  const r = await api("export", await png()); if (r.saved) toast("Saved as PNG.");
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
api("state").then(loadMod).catch(e => toast(e.message, true)).finally(() => sync());
