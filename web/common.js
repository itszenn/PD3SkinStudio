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
