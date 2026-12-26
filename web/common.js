const $ = id => document.getElementById(id);
const EDITOR = document.body.dataset.editor; // "pillow" or "phone"
let busy = false;

async function api(path, body) {
  // The window can only pass plain bytes on, not blobs.
  if (body instanceof Blob) body = await body.arrayBuffer();
  const r = await fetch(`/api/${EDITOR}/${path}`, body === undefined ? {} : { method: "POST", body });
  const kind = r.headers.get("Content-Type");
  if (kind === "image/png") return r.blob();
  if (kind === "application/octet-stream") return r.arrayBuffer();
  const j = await r.json();
  if (!r.ok) throw new Error(j.error);
  return j;
}

let toastTimer;
function toast(msg, bad = false) {
  const t = $("toast"); t.textContent = msg; t.className = "on" + (bad ? " bad" : "");
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { t.className = bad ? "bad" : ""; }, bad ? 7000 : 3500);
}

// The pixels of a canvas as they are. Making a PNG of many frames takes seconds.
function raw(c) {
  const px = c.getContext("2d").getImageData(0, 0, c.width, c.height).data, out = new Uint8Array(12 + px.length / 4 * 3), v = new DataView(out.buffer);
  out.set([82, 65, 87, 48]); v.setUint32(4, c.width, true); v.setUint32(8, c.height, true);
  for (let i = 0, k = 12; i < px.length; i += 4) { out[k++] = px[i]; out[k++] = px[i + 1]; out[k++] = px[i + 2]; }
  return out;
}
async function task(button, label, fn) {
  if (busy) return;
  const text = button.textContent; busy = true; button.textContent = label; sync();
  try { await fn(); } catch (e) { toast(e.message, true); }
  busy = false; button.textContent = text; sync();
}

// Shown instead of the editor while there is no mod to edit.
function setup(state) {
  document.body.classList.toggle("empty", !!state.missing);
  $("setup").hidden = !state.missing;
  if (!state.missing) return;
  $("problem").hidden = !state.folder;
  $("problem").textContent = state.error;
  if ($("install")) $("install").hidden = !state.game;
}

const last = p => p.split(/[\\/]/).filter(Boolean).pop();

for (const b of document.querySelectorAll("nav button")) {
  b.setAttribute("aria-current", b.dataset.show === EDITOR);
  b.onclick = () => parent.show(b.dataset.show);
}

/* ---------- list of picture sets ---------- */
function reveal(i) { // scrolls only as far as needed
  ends(); // the arrows take room
  const list = $("setList"), b = list.children[i]; if (!b) return;
  const l = list.getBoundingClientRect(), r = b.getBoundingClientRect();
  if (r.left < l.left + 3) list.scrollLeft -= l.left + 3 - r.left; else if (r.right > l.right - 3) list.scrollLeft += r.right - l.right + 3;
  ends();
}
function ends() { // the arrows are there when not all sets fit
  const list = $("setList"), more = list.scrollWidth > $("setBox").clientWidth + 1;
  $("setPrev").hidden = $("setNext").hidden = !more;
  $("setPrev").classList.toggle("off", list.scrollLeft < 2);
  $("setNext").classList.toggle("off", list.scrollLeft > list.scrollWidth - list.clientWidth - 2);
}
for (const [id, d] of [["setPrev", -1], ["setNext", 1]]) $(id).onclick = () => $("setList").scrollBy({ left: d * $("setList").clientWidth * .8, behavior: "smooth" });
$("setBox").addEventListener("wheel", e => {
  if ($("setPrev").hidden) return;
  e.preventDefault(); $("setList").scrollLeft += e.deltaX || e.deltaY;
}, { passive: false });
$("setList").addEventListener("scroll", ends, { passive: true });
new ResizeObserver(ends).observe($("setBox")); new MutationObserver(ends).observe($("setList"), { childList: true });
