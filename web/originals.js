// Keeps the files behind the pictures in a mod, so they can still be adjusted after the program was closed.
// A mod only holds finished pictures. Each set in it has a print; here is noted which file and which
// settings made the set with that print. Everything stays on this computer.
const Originals = (() => {
  const MODS = 3; // remembered mods for each editor
  let base;
  const done = r => new Promise((yes, no) => { r.onsuccess = () => yes(r.result); r.onerror = () => no(r.error); });
  const open = () => base ||= (() => {
    const r = indexedDB.open("originals", 1);
    r.onupgradeneeded = () => { r.result.createObjectStore("files"); r.result.createObjectStore("mods"); };
    return done(r);
  })();
  const range = () => IDBKeyRange.bound(EDITOR + "|", EDITOR + "|\uffff");
  return {
    // print of a set -> { part: how it was made }
    async recall() {
      try {
        const mods = await done((await open()).transaction("mods").objectStore("mods").getAll(range()));
        return new Map(mods.sort((a, b) => a.time - b.time).flatMap(m => m.sets));
      } catch { return new Map(); }
    },
    async file(id) { return done((await open()).transaction("files").objectStore("files").get(id)); },
    // Notes the sets of a mod, stores new files and drops files that no remembered mod uses.
    async keep(folder, sets, blobs) {
      const t = (await open()).transaction(["files", "mods"], "readwrite"), files = t.objectStore("files"), mods = t.objectStore("mods");
      const end = new Promise((yes, no) => { t.oncomplete = yes; t.onerror = t.onabort = () => no(t.error || new Error("not stored")); });
      const have = new Set(await done(files.getAllKeys()));
      for (const [id, blob] of blobs) if (!have.has(id)) files.put(blob, id);
      mods.put({ time: Date.now(), sets: [...sets] }, `${EDITOR}|${folder.toLowerCase()}`);
      const [keys, notes] = await Promise.all([done(mods.getAllKeys(range())), done(mods.getAll(range()))]);
      notes.map((m, i) => [m.time, keys[i]]).sort((a, b) => b[0] - a[0]).slice(MODS).forEach(m => mods.delete(m[1]));
      const used = new Set((await done(mods.getAll())).flatMap(m => m.sets).flatMap(s => Object.values(s[1])).map(p => p?.id));
      for (const id of await done(files.getAllKeys())) if (!used.has(id)) files.delete(id);
      return end;
    },
  };
})();
const origin = blob => ({ id: crypto.randomUUID(), blob });
// How a picture was made, from the part's own values. Null when its file is not known.
const made = (part, keys) => part.recipe || (part.origin ? Object.fromEntries([["id", part.origin.id], ...keys.map(k => [k, part[k]])]) : null);
const NOT_KEPT = "Applied, but the original files could not be stored. Add them again to adjust them after a restart.";
