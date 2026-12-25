// Liquid glass: a displacement map for each panel bends the backdrop at its edges.
(() => {
  const NS = "http://www.w3.org/2000/svg", svg = document.getElementById("lenses");
  const BEZEL = 30, DEPTH = 64;

  function lensMap(w, h, r) {
    const c = new OffscreenCanvas(w, h), g = c.getContext("2d"), img = g.createImageData(w, h), d = img.data;
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const px = x + .5 - w / 2, py = y + .5 - h / 2;
      const qx = Math.abs(px) - (w / 2 - r), qy = Math.abs(py) - (h / 2 - r);
      const ox = Math.max(qx, 0), oy = Math.max(qy, 0), len = Math.hypot(ox, oy);
      const inside = r - len - Math.min(Math.max(qx, qy), 0); // distance to the edge
      let nx = 0, ny = 0;
      if (len > 0) { nx = ox / len; ny = oy / len; } else if (qx > qy) nx = 1; else ny = 1;
      const t = Math.min(Math.max(1 - inside / BEZEL, 0), 1);
      const bend = 1 - Math.sqrt(1 - t * t); // round, convex profile
      const i = (y * w + x) * 4;
      d[i] = 128 - Math.sign(px) * nx * bend * 127;
      d[i + 1] = 128 - Math.sign(py) * ny * bend * 127;
      d[i + 2] = 128; d[i + 3] = 255;
    }
    g.putImageData(img, 0, 0);
    return c.convertToBlob().then(b => new Promise(ok => {
      const f = new FileReader(); f.onload = () => ok(f.result); f.readAsDataURL(b);
    }));
  }

  const el = (name, attrs, parent) => {
    const e = document.createElementNS(NS, name);
    for (const k in attrs) e.setAttribute(k, attrs[k]);
    return parent.appendChild(e);
  };

  async function fit(node, id) {
    const w = Math.round(node.offsetWidth), h = Math.round(node.offsetHeight);
    if (!w || !h || node.lens === `${w}x${h}`) return;
    node.lens = `${w}x${h}`;
    const r = Math.min(+node.dataset.radius, w / 2, h / 2), href = await lensMap(w, h, r);
    if (node.lens !== `${w}x${h}`) return;
    document.getElementById(id)?.remove();
    const f = el("filter", { id, x: 0, y: 0, width: w, height: h, filterUnits: "userSpaceOnUse", "color-interpolation-filters": "sRGB" }, svg);
    el("feGaussianBlur", { in: "SourceGraphic", stdDeviation: 5, result: "soft" }, f);
    el("feImage", { href, x: 0, y: 0, width: w, height: h, preserveAspectRatio: "none", result: "map" }, f);
    // Each colour bends a little differently, like real glass.
    [["R", 1], ["G", .94], ["B", .88]].forEach(([ch, k], n) => {
      el("feDisplacementMap", { in: "soft", in2: "map", scale: DEPTH * k, xChannelSelector: "R", yChannelSelector: "G", result: "d" + ch }, f);
      const rows = [0, 1, 2].map(m => m === n ? [0, 1, 2].map(j => +(j === n)).join(" ") + " 0 0" : "0 0 0 0 0");
      el("feColorMatrix", { in: "d" + ch, values: rows.join(" ") + " 0 0 0 1 0", result: "c" + ch }, f);
    });
    el("feBlend", { in: "cR", in2: "cG", mode: "screen", result: "rg" }, f);
    el("feBlend", { in: "rg", in2: "cB", mode: "screen" }, f);
    node.style.backdropFilter = `url(#${id}) saturate(1.45)`;
  }

  document.querySelectorAll(".glass").forEach((node, i) => {
    node.style.setProperty("--r", node.dataset.radius + "px");
    node.addEventListener("scroll", () => node.style.setProperty("--scroll", node.scrollTop + "px"), { passive: true });
    let timer;
    new ResizeObserver(() => { clearTimeout(timer); timer = setTimeout(fit, 80, node, "lens" + i); }).observe(node);
  });
  // The light on the rim follows the pointer.
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) addEventListener("pointermove", e => {
    for (const n of document.querySelectorAll(".glass")) {
      const b = n.getBoundingClientRect();
      const a = Math.atan2(e.clientY - b.top - b.height / 2, e.clientX - b.left - b.width / 2);
      n.style.setProperty("--spin", a * 180 / Math.PI + 90 + "deg");
    }
  }, { passive: true });
})();
