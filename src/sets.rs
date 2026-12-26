//! Adds more pictures to a pillow mod.
//!
//! Each picture gets its own texture and material. The materials become extra slots of the thrown
//! and the carried pillow model, which no part of the model uses, so the game loads and keeps them with the model.
//! The carried pillow can also get every picture with front and back exchanged.
//! A script then only has to copy one of the slots to the first one.
use crate::error::{Error, Result, err, fail};
use crate::iostore::{Store, find, u32_at, u64_at};
use crate::zen::{Open, chunk, contents, pack, place, wide};
use std::collections::BTreeMap;

const MATERIAL: &str = "/BodyPillowLoot/Materials/M_BodyPillow";
const TEXTURE: &str = "/BodyPillowLoot/Textures/T_BodyPillow";
/// The thrown pillow, and the one on a back.
const MODELS: [&str; 2] = ["/Game/Gameplay/Player/Props/Moneybag_01/Meshes/SK_MoneyBag_01_World_PD3", CARRIED];
const CARRIED: &str = "/Game/Gameplay/Player/Props/Moneybag_01/Meshes/SK_MoneyBag_01_PD3";
const SLOT: usize = 40;
/// Pictures besides the first one.
pub const MAX: usize = 11;

fn odd() -> Error {
    err("This pillow mod is not built as expected, so more pictures cannot be added.")
}

/// Packages in the container and what each of them uses.
fn listed(b: &[u8]) -> Option<BTreeMap<u64, Vec<u64>>> {
    let count = u32_at(b, 16)? as usize;
    let mut out = BTreeMap::new();
    for n in 0..count {
        let entry = 24 + 8 * count + 16 * n;
        let (uses, away) = (u32_at(b, entry)? as usize, u32_at(b, entry + 4)? as usize);
        let ids = (0..uses).map(|k| u64_at(b, entry + away + 8 * k)).collect::<Option<_>>()?;
        out.insert(u64_at(b, 20 + 8 * n)?, ids);
    }
    Some(out)
}

/// A cooked texture and its picture data.
pub type Picture = (Vec<u8>, Vec<u8>);
type Files = (Vec<u8>, Vec<u8>);

struct Parts {
    id: u64,
    chunks: BTreeMap<[u8; 12], Vec<u8>>,
    uses: BTreeMap<u64, Vec<u64>>,
}

fn short(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}
/// A number at the end would be split from the name by the game, so the names get a letter.
fn paths(n: usize) -> [String; 2] {
    [TEXTURE, MATERIAL].map(|p| format!("{p}{}", char::from(b'B' + n as u8)))
}
/// The same for a picture with its sides exchanged. Picture 0 is the first one.
fn turned_paths(n: usize) -> [String; 2] {
    [TEXTURE, MATERIAL].map(|p| format!("{p}Turned{}", char::from(b'A' + n as u8)))
}
fn has(store: &Store, path: &str) -> bool {
    let id = chunk(wide(path), 1);
    (0..store.count).any(|i| store.id(i) == id)
}
/// The list of material slots: how many, then the first one, which uses M_BodyPillow.
fn slots(model: &Open, count: usize) -> Result<usize> {
    let head = [count as i32, -2].map(i32::to_le_bytes).concat();
    let first = find(&model.data, &head, 0).ok_or_else(odd)?;
    let twice = find(&model.data, &head, first + 1).is_some_and(|p| p < first + 4 + SLOT);
    let known = model.packages.first().is_some_and(|p| p == MATERIAL) && model.data.len() > first + 4 + SLOT * count;
    if twice || !known { Err(odd()) } else { Ok(first) }
}

impl Parts {
    fn read(store: &Store) -> Result<Parts> {
        let mut chunks = BTreeMap::new();
        for i in 0..store.count {
            chunks.insert(store.id(i).try_into().map_err(|_| odd())?, store.read(i, usize::MAX)?);
        }
        let old = chunks.remove(&chunk(store.container, 6)).ok_or_else(odd)?;
        let uses = listed(&old).ok_or_else(odd)?;
        if contents(store.container, uses.clone().into_iter().collect()) != old {
            return Err(odd());
        }
        Ok(Parts { id: store.container, chunks, uses })
    }

    fn package(&self, path: &str) -> Result<Open> {
        self.chunks.get(&chunk(wide(path), 1)).and_then(|b| Open::read(b)).ok_or_else(odd)
    }

    fn files(mut self) -> Result<Files> {
        let mut names = BTreeMap::new();
        for (id, data) in self.chunks.iter().filter(|c| c.0[11] == 1) {
            let path = Open::read(data).and_then(|p| p.names.last().cloned()).ok_or_else(odd)?;
            names.insert(id[..8].to_vec(), place(&path));
        }
        self.chunks.insert(chunk(self.id, 6), contents(self.id, self.uses.into_iter().collect()));
        let files: Vec<_> = self
            .chunks
            .keys()
            .filter_map(|id| Some((*id, format!("{}.{}", names.get(&id[..8])?, if id[11] == 1 { "uasset" } else { "ubulk" }))))
            .collect();
        let all: Vec<_> = self.chunks.iter().map(|(id, data)| (*id, &data[..])).collect();
        Ok(pack(self.id, &all, &files))
    }
}

/// How many pictures the mod has besides the first one.
pub fn count(store: &Store) -> usize {
    (0..MAX).take_while(|n| has(store, &paths(*n)[1])).count()
}

/// Whether the carried pillow has the pictures with exchanged sides too.
pub fn turned(store: &Store) -> bool {
    has(store, &turned_paths(0)[1])
}

/// `turned` is empty, or has every picture of the mod, the first one too, with exchanged sides.
pub fn add(store: &Store, pictures: &[Picture], turned: &[Picture]) -> Result<Files> {
    if pictures.len() > MAX {
        return fail(format!("A pillow mod can have up to {} pictures.", MAX + 1));
    }
    let mut p = Parts::read(store)?;
    let material = p.package(MATERIAL)?;
    if material.packages != [TEXTURE] || material.objects != [wide(short(TEXTURE))] || material.names[0] != short(TEXTURE) {
        return Err(odd());
    }
    let extra: Vec<_> = (0..pictures.len()).map(paths).collect();
    let sides: Vec<_> = (0..turned.len()).map(turned_paths).collect();
    for ([t, m], (asset, picture)) in extra.iter().chain(&sides).zip(pictures.iter().chain(turned)) {
        let mut texture = Open::read(asset).ok_or_else(odd)?;
        texture.rename(t);
        let mut copy = p.package(MATERIAL)?;
        copy.rename(m);
        copy.names[0] = short(t).to_string();
        copy.packages = vec![t.clone()];
        copy.objects = vec![wide(short(t))];

        p.chunks.insert(chunk(wide(t), 1), texture.write());
        p.chunks.insert(chunk(wide(t), 2), picture.clone());
        p.chunks.insert(chunk(wide(m), 1), copy.write());
        p.uses.insert(wide(t), vec![]);
        p.uses.insert(wide(m), vec![wide(t)]);
    }
    for path in MODELS {
        let used: Vec<_> = extra.iter().chain(sides.iter().filter(|_| path == CARRIED)).map(|s| &s[1]).collect();
        if used.is_empty() {
            continue;
        }
        let mut model = p.package(path)?;
        let first = slots(&model, 1)?;
        let slot = model.data[first + 4..first + 4 + SLOT].to_vec();
        let mut more = Vec::new();
        for m in &used {
            more.extend(model.link(m).to_le_bytes());
            more.extend(&slot[4..]);
            p.uses.get_mut(&wide(path)).ok_or_else(odd)?.push(wide(m));
        }
        model.insert(first + 4 + SLOT, &more);
        model.data[first..first + 4].copy_from_slice(&(1 + used.len() as u32).to_le_bytes());
        p.chunks.insert(chunk(wide(path), 1), model.write());
    }
    p.files()
}

/// Takes the pictures out again: the mod as it was before `add`, and the pictures.
pub fn split(store: &Store) -> Result<(Files, Vec<Picture>)> {
    let count = count(store);
    let sides = if turned(store) { 1 + count } else { 0 };
    let mut p = Parts::read(store)?;
    for path in MODELS {
        let mut model = p.package(path)?;
        let mut used = if path == CARRIED { sides } else { 0 };
        // The first version with several pictures changed only the thrown pillow.
        if model.packages.contains(&paths(0)[1]) {
            used += count;
        }
        if used == 0 {
            continue;
        }
        let first = slots(&model, 1 + used)?;
        model.cut(first + 4 + SLOT, SLOT * used);
        model.data[first..first + 4].copy_from_slice(&1u32.to_le_bytes());
        model.unlink(used).ok_or_else(odd)?;
        p.chunks.insert(chunk(wide(path), 1), model.write());
    }
    let mut out = Vec::new();
    for (n, [t, m]) in (0..count).map(paths).chain((0..sides).map(turned_paths)).enumerate() {
        let mut texture = p.package(&t)?;
        texture.rename(TEXTURE);
        let picture = p.chunks.remove(&chunk(wide(&t), 2)).ok_or_else(odd)?;
        if n < count {
            out.push((texture.write(), picture));
        }
        p.chunks.remove(&chunk(wide(&t), 1));
        p.chunks.remove(&chunk(wide(&m), 1));
        p.uses.remove(&wide(&t));
        p.uses.remove(&wide(&m));
        for path in MODELS {
            p.uses.get_mut(&wide(path)).ok_or_else(odd)?.retain(|u| *u != wide(&m));
        }
    }
    Ok((p.files()?, out))
}
