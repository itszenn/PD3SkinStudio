//! Writes Unreal 5.5 files from scratch: cooked packages, the .utoc/.ucas pair that holds them,
//! and the empty .pak the game needs next to it.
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

pub struct Asset {
    /// Game path of the package.
    pub path: &'static str,
    /// Packages it loads.
    pub uses: Vec<&'static str>,
    pub data: Vec<u8>,
}

/// Tells the game which packages are inside and what each of them needs.
fn contents(container: u64, assets: &[Asset]) -> Vec<u8> {
    let mut list: Vec<(u64, Vec<u64>)> =
        assets.iter().map(|a| (wide(a.path), a.uses.iter().map(|u| wide(u)).collect())).collect();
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
    let chunk = |id: u64, kind: u8| -> [u8; 12] {
        std::array::from_fn(|i| {
            if i < 8 {
                id.to_le_bytes()[i]
            } else if i == 11 {
                kind
            } else {
                0
            }
        })
    };
    let own = contents(id, assets);
    let mut all: Vec<([u8; 12], &[u8])> = assets.iter().map(|a| (chunk(wide(a.path), 1), &a.data[..])).collect();
    all.push((chunk(id, 6), &own));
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
    let paths: Vec<_> = assets
        .iter()
        .map(|a| {
            let place = places.iter().position(|p| ids[*p] == chunk(wide(a.path), 1)).unwrap_or(0);
            (format!("{}.uasset", a.path.replacen("/Game/", "PAYDAY3/Content/", 1)), place as u32)
        })
        .collect();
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
