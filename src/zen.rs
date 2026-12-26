//! Writes Unreal 5.5 files from scratch: cooked packages, the .utoc/.ucas pair that holds them,
//! and the empty .pak the game needs next to it.
use crate::iostore::{u32_at, u64_at};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;

pub const BLOCK: usize = 65536;
const END: [u8; 4] = [0xc1, 0x83, 0x2a, 0x9e];
const NONE: u64 = u64::MAX;

pub fn city(data: &[u8]) -> u64 {
    cityhasher::hash(data)
}

/// Unreal hashes most paths in lower case UTF-16.
pub fn wide(text: &str) -> u64 {
    city(&text.to_lowercase().encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>())
}

/// Reference to a class or object that is part of the engine.
pub fn script(path: &str) -> u64 {
    wide(path) & !(3 << 62) | 1 << 62
}

/// Reference to an object in another package, by position in the two lists of this package.
pub fn external(package: u64, hash: u64) -> u64 {
    2 << 62 | package << 32 | hash
}

fn ints(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}
fn longs(v: &[u64]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn names(list: &[&str]) -> Vec<u8> {
    if list.is_empty() {
        return ints(&[0]);
    }
    let mut out = ints(&[list.len() as u32, list.iter().map(|n| n.len() as u32).sum()]);
    out.extend(0xc164_0000u64.to_le_bytes()); // the hash that is used: CityHash64
    out.extend(longs(&list.iter().map(|n| city(n.to_lowercase().as_bytes())).collect::<Vec<_>>()));
    out.extend(list.iter().flat_map(|n| (n.len() as u16).to_be_bytes()));
    out.extend(list.concat().as_bytes());
    out
}

/// A cooked package with one object in it.
pub struct Package<'a> {
    /// The last one is the path of the package, the one before it the object.
    pub names: &'a [&'a str],
    pub imports: &'a [u64],
    /// Positions in `imports`.
    pub class: usize,
    pub template: usize,
    pub flags: u32,
    /// Objects needed before this one is loaded, as import positions.
    pub needs: &'a [u32],
    /// Packages, and the objects used from them.
    pub packages: &'a [&'a str],
    pub objects: &'a [&'a str],
    /// Offset and length of picture data inside `data`.
    pub bulk: Option<(u64, u64)>,
    pub cooked: u32,
}

impl Package<'_> {
    pub fn write(&self, data: &[u8]) -> Vec<u8> {
        let object = self.names.len() as u32 - 2;
        let mut out = vec![0; 52];
        out.extend(names(self.names));
        let pad = (out.len() + 8).next_multiple_of(8) - out.len() - 8;
        out.extend((pad as u64).to_le_bytes());
        out.resize(out.len() + pad, 0);
        match self.bulk {
            Some((at, size)) => out.extend(longs(&[32, at, NONE, size, 0x48])),
            None => out.extend(longs(&[0])),
        }
        let mut at = vec![out.len() as u32];
        out.extend(longs(&self.objects.iter().map(|o| wide(o)).collect::<Vec<_>>()));
        at.push(out.len() as u32);
        out.extend(longs(self.imports));
        at.push(out.len() as u32);
        let name = self.names[object as usize];
        out.extend(longs(&[0, data.len() as u64, object as u64, NONE, self.imports[self.class], NONE]));
        out.extend(longs(&[self.imports[self.template], wide(name), self.flags as u64]));
        at.push(out.len() as u32);
        out.extend(ints(&[0, 0, 0, 1])); // create the object, then fill it
        at.push(out.len() as u32);
        out.extend(ints(&[0, 0, 0, self.needs.len() as u32, 0]));
        at.push(out.len() as u32);
        out.extend(self.needs.iter().flat_map(|n| (!n).to_le_bytes()));
        at.push(out.len() as u32);
        out.extend(names(self.packages));
        out.resize(out.len() + 4 * self.packages.len(), 0);

        let head = [&[0, out.len() as u32, object + 1, 0, 0x8000_2200, self.cooked][..], &at].concat();
        out[..52].copy_from_slice(&ints(&head));
        out.extend(data);
        out.extend(END);
        out
    }
}

/// A package taken apart, to rename it or to let it use more packages.
pub struct Open {
    head: [u32; 13],
    pub names: Vec<String>,
    bulk: Vec<u64>,
    pub objects: Vec<u64>,
    pub imports: Vec<u64>,
    exports: Vec<u8>,
    bundles: Vec<u8>,
    needs: Vec<u32>,
    needed: Vec<u32>,
    pub packages: Vec<String>,
    pub data: Vec<u8>,
}

fn u32s(b: &[u8]) -> Vec<u32> {
    b.as_chunks().0.iter().map(|x| u32::from_le_bytes(*x)).collect()
}
fn u64s(b: &[u8]) -> Vec<u64> {
    b.as_chunks().0.iter().map(|x| u64::from_le_bytes(*x)).collect()
}

/// A list of names, and where it ends. Only plain text is supported.
fn read_names(b: &[u8], at: usize) -> Option<(Vec<String>, usize)> {
    let count = u32_at(b, at)? as usize;
    if count == 0 {
        return Some((vec![], at + 4));
    }
    let sizes = at + 16 + 8 * count;
    let mut end = sizes + 2 * count;
    let mut out = Vec::new();
    for size in b.get(sizes..end)?.as_chunks::<2>().0 {
        let size = u16::from_be_bytes(*size) as usize;
        out.push(String::from_utf8(b.get(end..end + size)?.to_vec()).ok().filter(|t| t.is_ascii())?);
        end += size;
    }
    Some((out, end))
}

impl Open {
    /// `None` when writing it again would not give the same bytes.
    pub fn read(b: &[u8]) -> Option<Open> {
        let head: [u32; 13] = u32s(b.get(..52)?).try_into().ok()?;
        let part = |k: usize| b.get(head[k] as usize..head.get(k + 1).map_or(head[1], |x| *x) as usize);
        let (names, end) = read_names(b, 52)?;
        let bulk = end + 8 + usize::try_from(u64_at(b, end)?).ok()?;
        let out = Open {
            names,
            bulk: u64s(b.get(bulk + 8..head[6] as usize)?),
            objects: u64s(part(6)?),
            imports: u64s(part(7)?),
            exports: part(8)?.to_vec(),
            bundles: part(9)?.to_vec(),
            needs: u32s(part(10)?),
            needed: u32s(part(11)?),
            packages: read_names(b, head[12] as usize)?.0,
            data: b.get(head[1] as usize..)?.to_vec(),
            head,
        };
        (out.needs.len() == 5 && out.exports.len() == 72 && out.write() == b).then_some(out)
    }

    pub fn write(&self) -> Vec<u8> {
        let refs = |l: &[String]| names(&l.iter().map(String::as_str).collect::<Vec<_>>());
        let mut out = vec![0; 52];
        out.extend(refs(&self.names));
        let pad = (out.len() + 8).next_multiple_of(8) - out.len() - 8;
        out.extend((pad as u64).to_le_bytes());
        out.resize(out.len() + pad, 0);
        out.extend((8 * self.bulk.len() as u64).to_le_bytes());
        out.extend(longs(&self.bulk));
        let mut head = self.head;
        let parts = [
            longs(&self.objects),
            longs(&self.imports),
            self.exports.clone(),
            self.bundles.clone(),
            ints(&self.needs),
            ints(&self.needed),
        ];
        for (k, part) in parts.iter().enumerate() {
            head[6 + k] = out.len() as u32;
            out.extend(part);
        }
        head[12] = out.len() as u32;
        out.extend(refs(&self.packages));
        out.resize(out.len() + 4 * self.packages.len(), 0);
        head[1] = out.len() as u32;
        out[..52].copy_from_slice(&ints(&head));
        out.extend(&self.data);
        out
    }

    /// Gives the package and its object another name. Both keep their place in the list of names.
    pub fn rename(&mut self, path: &str) {
        let n = self.names.len();
        let object = path.rsplit('/').next().unwrap_or_default();
        self.names[n - 1] = path.to_string();
        self.names[n - 2] = object.to_string();
        self.exports[56..64].copy_from_slice(&wide(object).to_le_bytes());
    }

    /// Uses the object of another package. Returns the number that stands for it in `data`.
    pub fn link(&mut self, path: &str) -> i32 {
        self.imports.push(external(self.packages.len() as u64, self.objects.len() as u64));
        self.packages.push(path.to_string());
        self.objects.push(wide(path.rsplit('/').next().unwrap_or_default()));
        let number = !(self.imports.len() as i32 - 1);
        // Created before this one is filled.
        self.needed.insert((self.needs[1] + self.needs[2] + self.needs[3]) as usize, number as u32);
        self.needs[3] += 1;
        number
    }

    /// Takes back the last `count` calls of `link`.
    pub fn unlink(&mut self, count: usize) -> Option<()> {
        let end = (self.needs[1] + self.needs[2] + self.needs[3]) as usize;
        for list in [&mut self.objects, &mut self.imports] {
            list.truncate(list.len().checked_sub(count)?);
        }
        self.packages.truncate(self.packages.len().checked_sub(count)?);
        self.needs[3] = self.needs[3].checked_sub(count as u32)?;
        self.needed.drain(end.checked_sub(count)?..end);
        Some(())
    }

    /// Takes back `insert`.
    pub fn cut(&mut self, at: usize, size: usize) {
        self.data.drain(at..at + size);
        let left = u64_at(&self.exports, 8).unwrap_or(0) - size as u64;
        self.exports[8..16].copy_from_slice(&left.to_le_bytes());
        for entry in self.bulk.chunks_mut(4).filter(|e| e[0] >= (at + size) as u64) {
            entry[0] -= size as u64;
        }
    }

    pub fn insert(&mut self, at: usize, bytes: &[u8]) {
        self.data.splice(at..at, bytes.iter().copied());
        let size = u64_at(&self.exports, 8).unwrap_or(0) + bytes.len() as u64;
        self.exports[8..16].copy_from_slice(&size.to_le_bytes());
        for entry in self.bulk.chunks_mut(4).filter(|e| e[0] >= at as u64) {
            entry[0] += bytes.len() as u64;
        }
    }
}

/// Unreal finds a chunk with this hash instead of a search.
fn slot(seed: i32, id: &[u8]) -> u64 {
    let start = if seed == 0 { 0xcbf2_9ce4_8422_2325 } else { seed as i64 as u64 };
    id.iter().fold(start, |h, b| h.wrapping_mul(0x100_0000_01b3) ^ *b as u64)
}

/// Position of a chunk, or `None` when it is not in the table.
pub fn lookup(seeds: &[i32], count: usize, id: &[u8]) -> Option<usize> {
    match seeds[(slot(0, id) % seeds.len() as u64) as usize] {
        0 => None,
        s if s < 0 => Some((-(s + 1)) as usize),
        s => Some((slot(s, id) % count as u64) as usize),
    }
}

/// Seeds, and which chunk belongs in each place.
fn arrange(ids: &[[u8; 12]]) -> (Vec<i32>, Vec<usize>) {
    let n = ids.len();
    let mut groups = vec![Vec::new(); n];
    for (i, id) in ids.iter().enumerate() {
        groups[(slot(0, id) % n as u64) as usize].push(i);
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|g| std::cmp::Reverse(groups[*g].len()));
    let (mut seeds, mut places) = (vec![0; n], vec![None; n]);
    for g in order {
        let group = &groups[g];
        if let [one] = group[..] {
            let free = places.iter().position(Option::is_none).unwrap_or(0);
            seeds[g] = -(free as i32) - 1;
            places[free] = Some(one);
        } else if !group.is_empty() {
            for seed in 1.. {
                let spots: Vec<usize> = group.iter().map(|i| (slot(seed, &ids[*i]) % n as u64) as usize).collect();
                let alone = (1..spots.len()).all(|i| !spots[..i].contains(&spots[i]));
                if alone && spots.iter().all(|s| places[*s].is_none()) {
                    seeds[g] = seed;
                    group.iter().zip(spots).for_each(|(i, s)| places[s] = Some(*i));
                    break;
                }
            }
        }
    }
    (seeds, places.into_iter().flatten().collect())
}

fn text(s: &str) -> Vec<u8> {
    [&(s.len() as u32 + 1).to_le_bytes()[..], s.as_bytes(), &[0]].concat()
}

#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: Vec<(String, u32)>,
}

/// The list of file names, so tools can show what is inside.
fn directory(paths: &[(String, u32)]) -> Vec<u8> {
    let mut root = Folder::default();
    for (path, chunk) in paths {
        let mut parts: Vec<&str> = path.split('/').collect();
        let file = parts.pop().unwrap_or_default().to_string();
        parts.iter().fold(&mut root, |f, p| f.folders.entry(p.to_string()).or_default()).files.push((file, *chunk));
    }
    #[derive(Default)]
    struct Lists {
        folders: Vec<[u32; 4]>,
        files: Vec<[u32; 3]>,
        texts: Vec<String>,
    }
    fn add(f: &Folder, name: Option<&str>, l: &mut Lists) -> u32 {
        const NO: u32 = u32::MAX;
        let word = |s: &str, l: &mut Lists| {
            l.texts.push(s.to_string());
            l.texts.len() as u32 - 1
        };
        let me = l.folders.len();
        let name = name.map_or(NO, |n| word(n, l));
        l.folders.push([name, NO, NO, NO]);
        for (file, chunk) in f.files.iter().rev() {
            let w = word(file, l);
            l.files.push([w, l.folders[me][3], *chunk]);
            l.folders[me][3] = l.files.len() as u32 - 1;
        }
        for (name, child) in f.folders.iter().rev() {
            let c = add(child, Some(name), l);
            l.folders[c as usize][2] = l.folders[me][1];
            l.folders[me][1] = c;
        }
        me as u32
    }
    let mut l = Lists::default();
    add(&root, None, &mut l);
    let mut out = text("../../../");
    out.extend(ints(&[l.folders.len() as u32]));
    out.extend(ints(l.folders.as_flattened()));
    out.extend(ints(&[l.files.len() as u32]));
    out.extend(ints(l.files.as_flattened()));
    out.extend(ints(&[l.texts.len() as u32]));
    out.extend(l.texts.iter().flat_map(|t| text(t)));
    out
}

pub struct Asset<'a> {
    /// Game path of the package.
    pub path: &'a str,
    /// Packages it loads.
    pub uses: Vec<&'a str>,
    pub data: Vec<u8>,
}

/// Tells the game which packages are inside and what each of them needs.
pub fn contents(container: u64, mut list: Vec<(u64, Vec<u64>)>) -> Vec<u8> {
    list.sort();
    let mut out = [&b"nCoI"[..], &ints(&[4]), &longs(&[container])].concat();
    out.extend(ints(&[list.len() as u32]));
    out.extend(longs(&list.iter().map(|p| p.0).collect::<Vec<_>>()));
    let (mut fixed, mut ids) = (Vec::new(), Vec::new());
    for (n, (_, uses)) in list.iter().enumerate() {
        // The distance to the ids is counted from the field itself.
        let at = 16 * (list.len() - n) + 8 * ids.len();
        fixed.extend(if uses.is_empty() { [0; 4] } else { [uses.len() as u32, at as u32, 0, 0] });
        ids.extend(uses);
    }
    out.extend(ints(&[(4 * fixed.len() + 8 * ids.len()) as u32]));
    out.extend(ints(&fixed));
    out.extend(longs(&ids));
    out.extend([0; 24]); // no optional parts, translations, redirects or soft references
    out
}

/// The .utoc and .ucas, uncompressed.
pub fn container(id: u64, assets: &[Asset]) -> (Vec<u8>, Vec<u8>) {
    let own = contents(id, assets.iter().map(|a| (wide(a.path), a.uses.iter().map(|u| wide(u)).collect())).collect());
    let mut all: Vec<Chunk> = assets.iter().map(|a| (chunk(wide(a.path), 1), &a.data[..])).collect();
    all.push((chunk(id, 6), &own));
    let files: Vec<_> = assets.iter().map(|a| (chunk(wide(a.path), 1), format!("{}.uasset", place(a.path)))).collect();
    pack(id, &all, &files)
}

pub type Chunk<'a> = ([u8; 12], &'a [u8]);

/// Kind 1 is a package, 2 its picture data, 6 the list of packages.
pub fn chunk(id: u64, kind: u8) -> [u8; 12] {
    let mut out = [0; 12];
    out[..8].copy_from_slice(&id.to_le_bytes());
    out[11] = kind;
    out
}

/// Where the file of a package is, without its extension.
pub fn place(path: &str) -> String {
    match path.trim_start_matches('/').split_once('/') {
        Some(("Game", rest)) => format!("PAYDAY3/Content/{rest}"),
        Some((plugin, rest)) => format!("PAYDAY3/Mods/{plugin}/Content/{rest}"),
        None => path.to_string(),
    }
}

/// Uncompressed files with these chunks. `files` names the ones that tools should list.
pub fn pack(id: u64, all: &[Chunk], files: &[([u8; 12], String)]) -> (Vec<u8>, Vec<u8>) {
    let ids: Vec<_> = all.iter().map(|c| c.0).collect();
    let (seeds, places) = arrange(&ids);

    let (mut spans, mut blocks, mut metas, mut cas) = (Vec::<u8>::new(), Vec::<u8>::new(), Vec::<u8>::new(), Vec::<u8>::new());
    for i in &places {
        let data = all[*i].1;
        let first = blocks.len() / 12 * BLOCK;
        spans.extend(&(first as u64).to_be_bytes()[3..]);
        spans.extend(&(data.len() as u64).to_be_bytes()[3..]);
        for part in data.chunks(BLOCK) {
            let size = &(part.len() as u32).to_le_bytes()[..3];
            blocks.extend(&(cas.len() as u64).to_le_bytes()[..5]);
            blocks.extend([size, size, &[0]].concat());
            cas.extend(part);
            cas.resize(cas.len().next_multiple_of(16), 0);
        }
        metas.extend(&blake3::hash(data).as_bytes()[..20]);
        metas.extend([0; 4]);
    }
    let paths: Vec<_> =
        files.iter().map(|(id, path)| (path.clone(), places.iter().position(|p| ids[*p] == *id).unwrap_or(0) as u32)).collect();
    let dir = directory(&paths);

    let mut toc = b"-==--==--==--==-\x08\0\0\0".to_vec();
    toc.extend(ints(&[144, all.len() as u32, (blocks.len() / 12) as u32, 12, 1, 32, BLOCK as u32, dir.len() as u32, 1]));
    toc.extend(longs(&[id, 0, 0]));
    toc.extend(ints(&[9, seeds.len() as u32]));
    toc.extend(longs(&[NONE, 0, 0, 0, 0, 0, 0]));
    toc.extend(places.iter().flat_map(|p| ids[*p]));
    toc.extend(spans);
    toc.extend(seeds.iter().flat_map(|s| s.to_le_bytes()));
    toc.extend(blocks);
    toc.extend(b"Oodle");
    toc.extend([0; 27]);
    toc.extend(dir);
    toc.extend(metas);
    (toc, cas)
}

/// A .pak without files. The game looks for .pak files and then loads the pair of the same name.
pub fn empty_pak() -> Vec<u8> {
    let sha = |b: &[u8]| Sha1::digest(b).to_vec();
    let part = |at: u64, b: &[u8]| [&ints(&[1])[..], &longs(&[at, b.len() as u64]), &sha(b)].concat();
    let (hashes, folders) = ([0; 8], [0; 4]);
    let index = [&text("/")[..], &[0; 12], &part(106, &hashes), &part(114, &folders), &[0; 8]].concat();
    let mut out = [&index[..], &hashes, &folders].concat();
    out.extend([0; 17]); // not encrypted
    out.extend(ints(&[0x5a6f_12e1, 11]));
    out.extend(longs(&[0, index.len() as u64]));
    out.extend(sha(&index));
    out.extend([0; 160]);
    out
}
