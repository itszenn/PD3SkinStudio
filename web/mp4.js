// Reads the pictures of an MP4 or MOV one after the other. Asking a <video> for each picture decodes
// everything since the last key picture again and again. null for files this cannot read; the caller then uses <video>.
async function openMp4(file, width, height) {
  if (!window.VideoDecoder) return null;
  const bytes = async (from, to) => new DataView(await file.slice(from, to).arrayBuffer());
  const name = (d, p) => String.fromCharCode(d.getUint8(p), d.getUint8(p + 1), d.getUint8(p + 2), d.getUint8(p + 3));
  let moov = null;
  for (let p = 0; p + 8 <= file.size && !moov;) {
    const d = await bytes(p, Math.min(p + 16, file.size)); let size = d.getUint32(0), head = 8;
    if (size === 1) { size = Number(d.getBigUint64(8)); head = 16; } else if (!size) size = file.size - p;
    if (size < head) return null;
    if (name(d, 4) === "moov") moov = await bytes(p + head, p + size);
    p += size;
  }
  if (!moov) return null;
  const inside = (d, skip = 0) => { // the boxes in a box
    const out = {};
    for (let p = skip; p + 8 <= d.byteLength;) {
      const size = d.getUint32(p); if (size < 8 || p + size > d.byteLength) break;
      (out[name(d, p + 4)] ||= []).push(new DataView(d.buffer, d.byteOffset + p + 8, size - 8)); p += size;
    }
    return out;
  };
  const top = inside(moov); if (top.mvex) return null; // in fragments
  for (const trak of top.trak || []) {
    const t = inside(trak), mdia = inside(t.mdia[0]);
    if (name(mdia.hdlr[0], 8) !== "vide") continue;
    const tkhd = t.tkhd[0], m = tkhd.getUint8(0) ? 52 : 40;
    const turn = [0, 4, 12, 16].map(k => tkhd.getInt32(m + k) / 65536), side = !turn[0]; // phones store upright videos lying down
    if (!["1,0,0,1", "0,1,-1,0", "-1,0,0,-1", "0,-1,1,0"].includes(turn.map(v => v || 0).join())) return null;
    const long = mdia.mdhd[0].getUint8(0), scale = mdia.mdhd[0].getUint32(long ? 20 : 12);
    const s = inside(inside(mdia.minf[0]).stbl[0]), config = codec(s.stsd[0]);
    if (!config) return null;
    Object.assign(config, { displayAspectWidth: side ? height : width, displayAspectHeight: side ? width : height });
    if (!(await VideoDecoder.isConfigSupported(config)).supported) return null;
    // The place of every picture in the file, and when it is shown.
    const count = s.stsz[0].getUint32(8), same = s.stsz[0].getUint32(4), pics = [];
    for (let i = 0; i < count; i++) pics.push({ size: same || s.stsz[0].getUint32(12 + i * 4), at: 0, time: 0, key: !s.stss });
    if (s.stss) for (let i = 0; i < s.stss[0].getUint32(4); i++) pics[s.stss[0].getUint32(8 + i * 4) - 1].key = true;
    const wide = !!s.co64, places = (s.co64 || s.stco)[0], groups = s.stsc[0], kinds = groups.getUint32(4);
    for (let c = 0, g = 0, i = 0; c < places.getUint32(4) && i < count; c++) {
      while (g + 1 < kinds && groups.getUint32(8 + (g + 1) * 12) <= c + 1) g++;
      let at = wide ? Number(places.getBigUint64(8 + c * 8)) : places.getUint32(8 + c * 4);
      for (let k = groups.getUint32(12 + g * 12); k && i < count; k--, i++) { pics[i].at = at; at += pics[i].size; }
    }
    for (let e = 0, i = 0, now = 0; e < s.stts[0].getUint32(4); e++)
      for (let k = s.stts[0].getUint32(8 + e * 8); k && i < count; k--, i++) { pics[i].time = now; now += s.stts[0].getUint32(12 + e * 8); }
    if (s.ctts) for (let e = 0, i = 0; e < s.ctts[0].getUint32(4); e++)
      for (let k = s.ctts[0].getUint32(8 + e * 8); k && i < count; k--, i++) pics[i].time += s.ctts[0].getInt32(12 + e * 8);
    const edits = t.edts && inside(t.edts[0]).elst?.[0];
    if (edits) {
      if (edits.getUint32(4) !== 1 || edits.getUint8(0)) return null; // cut or delayed
      const start = edits.getInt32(12); if (start < 0) return null;
      for (const p of pics) p.time -= start;
    }
    for (const p of pics) p.time /= scale;
    return { config, pics, turn: turn[0] === 1 ? null : turn, order: pics.map((_, i) => i).sort((a, b) => pics[a].time - pics[b].time) };
  }
  return null;

  function codec(stsd) {
    const size = stsd.getUint32(8), more = inside(new DataView(stsd.buffer, stsd.byteOffset + 16, size - 8), 78);
    const hex = (d, p) => d.getUint8(p).toString(16).padStart(2, "0"), two = n => String(n).padStart(2, "0");
    const of = (c, d, own = true) => ({ codec: c, ...(own && { description: new Uint8Array(d.buffer, d.byteOffset, d.byteLength) }) });
    if (more.avcC) { const d = more.avcC[0]; return of("avc1." + hex(d, 1) + hex(d, 2) + hex(d, 3), d); }
    // Not HEVC: decoders were seen to give its pictures in the wrong order.
    if (more.vpcC) { const d = more.vpcC[0]; return of(`vp09.${two(d.getUint8(4))}.${two(d.getUint8(5))}.${two(d.getUint8(6) >> 4)}`, d, false); }
    if (more.av1C) { const d = more.av1C[0], a = d.getUint8(1), b = d.getUint8(2); return of(`av01.${a >> 5}.${two(a & 31)}${b & 128 ? "H" : "M"}.${b & 64 ? "10" : "08"}`, d, false); }
    return null;
  }
}
function turned(img, [a, b, c, d]) {
  const w = img.width, h = img.height, o = new OffscreenCanvas(a ? w : h, a ? h : w), g = o.getContext("2d");
  g.setTransform(a, b, c, d, a + c < 0 ? o.width : 0, b + d < 0 ? o.height : 0); g.drawImage(img, 0, 0); img.close(); return o.transferToImageBitmap();
}
// Gives the pictures shown at these times (in order) to each(number, picture). rough: the key picture before each is enough.
async function decodeMp4(file, { config, pics, order, turn }, times, each, on, max, rough) {
  const wanted = new Map(), need = new Set(), keyOf = i => { while (i > 0 && !pics[i].key) i--; return i; };
  times.forEach((t, n) => {
    let a = 0, b = order.length - 1; // the last picture that starts at or before t
    while (a < b) { const c = a + b + 1 >> 1; if (pics[order[c]].time <= t + 1e-4) a = c; else b = c - 1; }
    const i = rough ? keyOf(order[a]) : order[a];
    wanted.set(i, [...wanted.get(i) || [], n]);
    for (let k = i; !need.has(k); k--) { need.add(k); if (pics[k].key || !k) break; }
  });
  const list = [...need].sort((a, b) => a - b), jobs = new Set(); let failed = null, buffer = null, from = 0, left = wanted.size;
  const decoder = new VideoDecoder({
    error: e => { failed = e; },
    output: frame => {
      const i = frame.timestamp, to = wanted.get(i);
      if (!to || !on() || failed) { frame.close(); return; }
      const job = shrink(frame, max).then(img => turn ? turned(img, turn) : img).then(img => { left--; for (const n of to) each(n, img, to.length > 1); }).catch(e => { failed = e; }).finally(() => { frame.close(); jobs.delete(job); });
      jobs.add(job);
    },
  });
  try {
    decoder.configure(config);
    for (let k = 0; k < list.length; k++) {
      const i = list[k], p = pics[i];
      while (decoder.decodeQueueSize > 12 || jobs.size > 6) { await new Promise(r => setTimeout(r, 2)); if (failed || !on()) break; }
      if (failed || !on()) break;
      if (!buffer || p.at < from || p.at + p.size > from + buffer.byteLength) { from = p.at; buffer = await file.slice(from, Math.max(from + 4e6, from + p.size)).arrayBuffer(); }
      decoder.decode(new EncodedVideoChunk({ type: p.key ? "key" : "delta", timestamp: i, data: new Uint8Array(buffer, p.at - from, p.size) }));
    }
    if (!failed && on()) await decoder.flush();
    await Promise.all(jobs);
  } finally { if (decoder.state !== "closed") decoder.close(); await Promise.allSettled(jobs); }
  if (failed) throw failed;
  if (left && on()) throw new Error("pictures are missing");
}
