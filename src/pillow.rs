//! The BodyPillowLoot mod: picture, size, shape and stiffness of the pillow.
use crate::error::{Error, Result, err, fail};
use crate::film::Film;
use crate::iostore::{Store, commit, find, keep, pair, walk};
use crate::shape::{Shape, V3, bounds, deform, unit};
use crate::{base, bc1, flip, phone, sets};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const FILE: &str = "BodyPillowLoot_P.utoc";
const PLATFORMS: [&str; 2] = ["Windows", "WinGDK"];
const TEXTURE: [u8; 8] = [0x1d, 0xe0, 0x75, 0x2d, 0xe2, 0xee, 0x17, 0x54]; // Textures/T_BodyPillow
pub const SIZE: usize = 1024;
const PLAIN: [u8; 3] = [232, 227, 218];
const VERTICES: usize = 7980;
const INDICES: usize = 37092;
// Distances from the vertex position buffer to the other buffers.
const TANGENTS: isize = 95802;
const UVS: isize = 223490;
const TRIANGLES: isize = -74184;
const WEIGHTS: isize = 351204; // four bone slots and four weights per point
/// Width of front and back together in the picture.
const SIDES: usize = 648;
const ROOT_SLOT: u8 = 2; // of top, bottom and middle
const BULK_MIPS: [usize; 4] = [1024, 512, 256, 128];
const INLINE_MIPS: [usize; 7] = [64, 32, 16, 8, 4, 2, 1];
/// Settings kept behind the .ucas data, where the game does not look.
/// Models that can be made stiff, and where that is noted.
const STIFF: [(&str, &str); 2] = [("world", "rigid"), ("worn", "rigidWorn")];
const MARK: &[u8] = b"PillowSkinStudio";

struct Mesh {
    name: &'static str,
    package: [u8; 8],
    /// Size of the asset, to recognise other versions of the model.
    length: usize,
    /// Bounding box: centre, half size, radius.
    bounds: usize,
    positions: usize,
    /// Half the original length in cm.
    half: f64,
    /// Which side stays in place per axis: -1 lowest, 0 centre, 1 highest.
    anchor: V3,
    /// Bones the points follow, as stored in the model: top, bottom, middle. Only where it can be made stiff.
    bones: Option<[u8; 3]>,
    /// Axes that hold width, length and thickness.
    axes: [usize; 3],
    signs: V3,
}

const MESHES: [Mesh; 3] = [
    Mesh {
        name: "worn",
        package: [0x4a, 0x3c, 0xa6, 0xf1, 0x84, 0x09, 0x13, 0xfc],
        length: 570101,
        bounds: 1041,
        positions: 154945,
        half: 50.0,
        anchor: [1.0, 0.0, 0.0],
        bones: Some([6, 7, 5]),
        axes: [1, 2, 0],
        signs: [1.0, 1.0, -1.0],
    },
    Mesh {
        name: "world",
        package: [0xbf, 0x3e, 0xdc, 0xe7, 0x2b, 0xb0, 0x85, 0x59],
        length: 569141,
        bounds: 939,
        positions: 153985,
        half: 55.0,
        anchor: [0.0, 0.0, -1.0],
        bones: Some([1, 2, 0]),
        axes: [0, 1, 2],
        signs: [1.0, -1.0, 1.0],
    },
    Mesh {
        name: "fp",
        package: [0xaa, 0x89, 0x98, 0x66, 0x86, 0x02, 0x97, 0x42],
        length: 570651,
        bounds: 1071,
        positions: 155495,
        half: 50.0,
        anchor: [0.0; 3],
        bones: None,
        axes: [2, 1, 0],
        signs: [1.0, 1.0, 1.0],
    },
];

fn odd_mesh() -> Error {
    err("The pillow model is not built as expected.")
}
fn odd_texture() -> Error {
    err("The texture is not in the expected format (DXT1, 1024×1024).")
}
fn no_backup() -> Error {
    err("There is no backup of the original mod. Please download and install the mod again.")
}

fn floats<const N: usize>(b: &[u8]) -> Vec<[f64; N]> {
    let v: Vec<f64> = b.as_chunks().0.iter().map(|c| f32::from_le_bytes(*c) as f64).collect();
    v.as_chunks().0.to_vec()
}

impl Mesh {
    fn get(name: &str) -> Option<&'static Mesh> {
        MESHES.iter().find(|m| m.name == name)
    }
    fn local(&self, v: V3) -> V3 {
        std::array::from_fn(|k| v[self.axes[k]] * self.signs[k])
    }
    fn world(&self, v: V3) -> V3 {
        let mut out = [0.0; 3];
        for k in 0..3 {
            out[self.axes[k]] = v[k] * self.signs[k];
        }
        out
    }
    fn read_bounds(&self, data: &[u8]) -> Result<[f64; 7]> {
        let raw = data.get(self.bounds..self.bounds + 56).ok_or_else(odd_mesh)?;
        let b: [f64; 7] = std::array::from_fn(|k| f64::from_le_bytes(std::array::from_fn(|i| raw[8 * k + i])));
        let scale = b[3].max(b[4]).max(b[5]) / self.half;
        if b.iter().all(|v| v.is_finite()) && scale > 0.5 * 0.99 && scale < 2.0 * 1.01 { Ok(b) } else { Err(odd_mesh()) }
    }
    /// Where a buffer starts, after checking the stride and count written in front of it.
    fn buffer(&self, data: &[u8], offset: isize, stride: usize, count: usize) -> Result<std::ops::Range<usize>> {
        let at = self.positions.checked_add_signed(offset).ok_or_else(odd_mesh)?;
        let head = [(stride as u32).to_le_bytes(), (count as u32).to_le_bytes()].concat();
        let range = at..at + stride * count;
        if data.get(at - 8..at) != Some(&head[..]) || range.end > data.len() {
            return Err(odd_mesh());
        }
        Ok(range)
    }
    fn parse(&self, data: &[u8]) -> Result<Parts> {
        let b = self.read_bounds(data)?;
        let positions = self.buffer(data, 16, 12, VERTICES)?;
        let basis = self.buffer(data, TANGENTS, 16, VERTICES)?;
        let points = floats::<3>(&data[positions.clone()]);
        let (lo, hi) = bounds(&points);
        if (0..3).any(|k| (lo[k] - (b[k] - b[k + 3])).abs() > 0.01 || (hi[k] - (b[k] + b[k + 3])).abs() > 0.01) {
            return Err(odd_mesh());
        }
        // Each point holds a tangent and a normal as four 16-bit numbers.
        let frame = [0, 8].map(|o| {
            let one = |p: &[u8]| {
                self.local(std::array::from_fn(|k| i16::from_le_bytes([p[o + 2 * k], p[o + 2 * k + 1]]) as f64 / 32767.0))
            };
            data[basis.clone()].chunks_exact(16).map(one).collect()
        });
        let uv = floats::<4>(&data[self.buffer(data, UVS, 8, 2 * VERTICES)?]).iter().map(|v| [v[0], v[1]]).collect();
        let index: Vec<usize> = data[self.buffer(data, TRIANGLES, 2, INDICES)?]
            .chunks_exact(2)
            .map(|i| u16::from_le_bytes([i[0], i[1]]) as usize)
            .collect();
        if index.iter().any(|i| *i >= VERTICES) {
            return Err(odd_mesh());
        }
        let points = points.iter().map(|p| self.local(std::array::from_fn(|k| p[k] - b[k]))).collect();
        Ok(Parts { bounds: b, positions, basis, points, frame: frame.into(), uv, triangles: index.as_chunks().0.to_vec() })
    }

    /// Starts from the original every time, so repeated changes do not add up errors.
    fn change(&self, original: &[u8], scale: f64, shape: Shape, rigid: bool) -> Result<Vec<u8>> {
        let mut data = original.to_vec();
        let p = self.parse(&data)?;
        let mut b = p.bounds;
        let (new, frame) = deform(&p.points, p.frame, &p.uv, &p.triangles, shape);
        let new: Vec<V3> = new.iter().map(|v| self.world(*v).map(|x| x * scale)).collect();
        let (lo, hi) = bounds(&new);
        for k in 0..3 {
            let (centre, half) = ((lo[k] + hi[k]) / 2.0, (hi[k] - lo[k]) / 2.0);
            let target = b[k] + (b[k + 3] - half) * self.anchor[k];
            for (v, out) in new.iter().zip(data[p.positions.clone()].chunks_exact_mut(12)) {
                out[4 * k..4 * k + 4].copy_from_slice(&((v[k] - centre + target) as f32).to_le_bytes());
            }
            b[k] = target;
            b[k + 3] = half;
        }
        b[6] = (b[3] * b[3] + b[4] * b[4] + b[5] * b[5]).sqrt();
        if shape != Shape::default() {
            for (o, vectors) in [0, 8].into_iter().zip(&frame) {
                for (v, out) in vectors.iter().zip(data[p.basis.clone()].chunks_exact_mut(16)) {
                    for (k, x) in self.world(unit(*v, 1e-9)).into_iter().enumerate() {
                        let x = (x * 32767.0).round_ties_even().clamp(-32767.0, 32767.0) as i16;
                        out[o + 2 * k..o + 2 * k + 2].copy_from_slice(&x.to_le_bytes());
                    }
                }
            }
        }
        if rigid {
            // Every point follows the middle bone, so the ends cannot swing on their own.
            let range = self.buffer(&data, WEIGHTS, 1, 8 * VERTICES)?;
            let before = &data[..self.positions - TRIANGLES.unsigned_abs()];
            let [top, bottom, middle] = self.bones.ok_or_else(odd_mesh)?;
            let map = [3, 0, 0, 0, top, 0, bottom, 0, middle, 0];
            let known = find(before, &map, 0).is_some_and(|p| find(before, &map, p + 1).is_none());
            if !known || data[range.clone()].chunks_exact(8).any(|w| w[4..].iter().map(|v| *v as u32).sum::<u32>() != 255) {
                return Err(odd_mesh());
            }
            for w in data[range].chunks_exact_mut(8) {
                w.copy_from_slice(&[ROOT_SLOT, 0, 0, 0, 255, 0, 0, 0]);
            }
        }
        for (v, out) in b.iter().zip(data[self.bounds..self.bounds + 56].chunks_exact_mut(8)) {
            out.copy_from_slice(&v.to_le_bytes());
        }
        Ok(data)
    }
}

struct Parts {
    bounds: [f64; 7],
    positions: std::ops::Range<usize>,
    basis: std::ops::Range<usize>,
    points: Vec<V3>,
    /// Tangents, then normals.
    frame: Vec<Vec<V3>>,
    uv: Vec<[f64; 2]>,
    triangles: Vec<[usize; 3]>,
}

struct Container {
    store: Store,
    asset: usize,
    bulk: usize,
    meshes: Vec<(&'static Mesh, usize)>,
    /// The first picture when it moves. `store` then has the still one that was there before.
    first: Option<Film>,
    /// Pictures after the first one. They are not in `store` while the mod is open.
    more: Vec<sets::Picture>,
    /// The carried pillow can show either side. Those pictures are made anew when the mod is written.
    turned: bool,
    extra: Map<String, Value>,
}

/// Exchanges front and back. They lie side by side, one of them upside down, so half a turn does it.
fn exchange(rgb: &[u8]) -> Vec<u8> {
    let mut out = rgb.to_vec();
    for (row, from) in out.chunks_exact_mut(3 * SIZE).zip(rgb.chunks_exact(3 * SIZE).rev()) {
        for (to, from) in row[..3 * SIDES].chunks_exact_mut(3).zip(from[..3 * SIDES].chunks_exact(3).rev()) {
            to.copy_from_slice(from);
        }
    }
    out
}

impl Container {
    fn load(base: &Path) -> Result<Container> {
        Container::new(Store::load(base)?)
    }

    /// The pillow that comes with this tool.
    fn built_in() -> Result<Container> {
        let (toc, cas) = base::files()?;
        Container::new(Store::new(toc, cas)?)
    }

    fn new(mut store: Store) -> Result<Container> {
        let mut extra = Map::new();
        if store.cas.ends_with(MARK) {
            let end = store.cas.len() - MARK.len() - 4;
            let size = store.cas[end..end + 4].iter().rev().fold(0, |v, b| v << 8 | *b as usize);
            if let Some(start) = end.checked_sub(size) {
                extra = serde_json::from_slice(&store.cas[start..end]).unwrap_or_default();
                store.cas.truncate(start);
            }
        }
        let (mut first, mut more) = (None, Vec::new());
        let turned = sets::turned(&store);
        if turned || sets::count(&store) > 0 || sets::moving(&store) {
            let (files, film, pictures) = sets::split(&store)?;
            store = Store::new(files.0, files.1)?;
            (first, more) = (film, pictures);
        }
        let chunk = |package: [u8; 8], kind: u8| {
            let id = [&package[..], &[0, 0, 0, kind]].concat();
            (0..store.count).find(|i| store.id(*i) == id)
        };
        let (Some(asset), Some(bulk)) = (chunk(TEXTURE, 1), chunk(TEXTURE, 2)) else {
            return fail("This mod has no T_BodyPillow texture. Please choose the folder of the BodyPillowLoot mod.");
        };
        let meshes =
            MESHES.iter().filter_map(|m| chunk(m.package, 1).filter(|i| store.span(*i).2 == m.length).map(|i| (m, i))).collect();
        Ok(Container { store, asset, bulk, meshes, first, more, turned, extra })
    }

    fn files(self) -> Result<(Vec<u8>, Vec<u8>)> {
        let sides = if self.turned {
            (0..=self.more.len()).map(|n| self.exchanged(n)).collect::<Result<Vec<_>>>()?
        } else {
            vec![]
        };
        let tail = Value::Object(self.extra).to_string().into_bytes();
        let (toc, mut cas) = if self.more.is_empty() && self.first.is_none() && !self.turned {
            (self.store.toc, self.store.cas)
        } else {
            sets::add(&self.store, self.first.as_ref(), &self.more, &sides)?
        };
        cas.extend(&tail);
        cas.extend((tail.len() as u32).to_le_bytes());
        cas.extend(MARK);
        Ok((toc, cas))
    }

    fn chunks(&self) -> Vec<usize> {
        [self.asset, self.bulk].into_iter().chain(self.meshes.iter().map(|m| m.1)).collect()
    }

    fn modified(&self) -> bool {
        self.chunks().iter().any(|i| self.store.plain(*i))
    }

    /// Names the original this file came from. Does not depend on anything the tool changes.
    fn identity(&self) -> String {
        // Mods with several pictures are written anew, so they carry the name with them.
        if let Some(origin) =
            self.extra.get("origin").and_then(Value::as_str).filter(|o| o.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return origin.to_string();
        }
        let mut h = Sha256::new();
        h.update(&self.store.toc[..self.store.blocks]);
        let skip = self.chunks();
        for i in (0..self.store.count).filter(|i| !skip.contains(i)) {
            h.update(self.store.hash(i));
        }
        h.finalize()[..8].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Offset of the 64-pixel mip inside the asset.
    fn inline_mips(asset: &[u8]) -> Result<usize> {
        let dims: Vec<u8> = BULK_MIPS
            .iter()
            .enumerate()
            .flat_map(|(n, s)| [*s as u32, *s as u32, 1, n as u32 + 1])
            .flat_map(u32::to_le_bytes)
            .collect();
        let start = find(asset, b"PF_DXT1\0", 0).and_then(|p| find(asset, &dims, p)).ok_or_else(odd_texture)? + dims.len();
        let mut q = start;
        for s in INLINE_MIPS {
            q += mip_bytes(s);
            let want: Vec<u8> = [s as u32, s as u32, 1].into_iter().flat_map(u32::to_le_bytes).collect();
            if asset.get(q..q + 12) != Some(&want[..]) {
                return Err(odd_texture());
            }
            q += 16;
        }
        Ok(start)
    }

    fn picture(&self, n: usize) -> Result<sets::Picture> {
        match n.checked_sub(1) {
            None if let Some(film) = &self.first => Ok(sets::Picture::Film(film.clone())),
            None => Ok(sets::Picture::Still(self.store.read(self.asset, usize::MAX)?, self.store.read(self.bulk, usize::MAX)?)),
            Some(n) => self.more.get(n).cloned().ok_or_else(odd_texture),
        }
    }

    /// Tells one picture from another.
    fn print(&self, n: usize) -> Result<String> {
        Ok(match self.picture(n)? {
            sets::Picture::Still(_, data) => blake3::hash(&data).to_hex()[..32].to_string(),
            sets::Picture::Film(film) => film.print(),
        })
    }

    fn image(&self, n: usize) -> Result<Vec<u8>> {
        let sets::Picture::Still(asset, data) = self.picture(n)? else { return Err(odd_texture()) };
        Self::inline_mips(&asset)?;
        let data = data.get(..mip_bytes(SIZE)).ok_or_else(odd_texture)?;
        Ok(bc1::decode(data, SIZE, SIZE))
    }

    fn film(&self, n: usize) -> Result<Option<Film>> {
        Ok(match self.picture(n)? {
            sets::Picture::Film(film) => Some(film),
            sets::Picture::Still(..) => None,
        })
    }

    /// A picture with front and back exchanged.
    fn exchanged(&self, n: usize) -> Result<sets::Picture> {
        match self.film(n)? {
            Some(film) => Ok(sets::Picture::Film(film.exchanged())),
            None => self.encode(&exchange(&self.image(n)?)),
        }
    }

    fn encode(&self, rgb: &[u8]) -> Result<sets::Picture> {
        let mut asset = self.store.read(self.asset, usize::MAX)?;
        let mut p = Self::inline_mips(&asset)?;
        let mips = bc1::mip_chain(rgb, SIZE, &[&BULK_MIPS[..], &INLINE_MIPS[..]].concat());
        let (bulk, inline) = mips.split_at(BULK_MIPS.len());
        for m in inline {
            asset[p..p + m.len()].copy_from_slice(m);
            p += m.len() + 16;
        }
        Ok(sets::Picture::Still(asset, bulk.concat()))
    }

    fn set_first(&mut self, picture: &sets::Picture) -> Result<()> {
        match picture {
            sets::Picture::Still(asset, bulk) => {
                self.first = None;
                self.store.write(self.bulk, bulk)?;
                self.store.write(self.asset, asset)
            }
            sets::Picture::Film(film) => {
                self.first = Some(film.clone());
                Ok(())
            }
        }
    }

    fn set_pictures(&mut self, list: &[Picture]) -> Result<()> {
        let same = |(n, p): (usize, &Picture)| matches!(p, Picture::Keep(k) if *k == n);
        if list.len() == 1 + self.more.len() && list.iter().enumerate().all(same) {
            return Ok(());
        }
        let origin = self.identity();
        let mut all = list
            .iter()
            .map(|p| match p {
                Picture::Keep(n) => self.picture(*n),
                Picture::New(rgb) => self.encode(rgb),
                Picture::Film(film) => Ok(sets::Picture::Film(film.clone())),
                Picture::Speed(n, speed) => {
                    let film = self.film(*n)?.ok_or_else(odd_texture)?;
                    Ok(sets::Picture::Film(film.with_speed(*speed)?))
                }
            })
            .collect::<Result<Vec<_>>>()?;
        if all.is_empty() {
            return fail("The pillow needs a picture.");
        }
        let more = all.split_off(1);
        if !matches!(list[0], Picture::Keep(0)) {
            self.set_first(&all[0])?;
        }
        if !more.is_empty() || !self.more.is_empty() || self.first.is_some() {
            self.extra.insert("origin".into(), json!(origin));
        }
        self.more = more;
        self.extra.remove("image");
        Ok(())
    }

    /// Current scale of each model the mod has.
    fn scales(&self) -> Result<Vec<(&'static str, f64)>> {
        self.meshes
            .iter()
            .map(|(m, i)| {
                let b = m.read_bounds(&self.store.read(*i, m.bounds + 56)?)?;
                let real = b[3].max(b[4]).max(b[5]) / m.half;
                // Smoothing changes the length a little, so the saved number wins when it is close.
                let note = self.extra.get("scales").and_then(|s| s.get(m.name)).and_then(Value::as_f64).unwrap_or(real);
                let v = if (note - real).abs() < 0.02 { note } else { real };
                Ok((m.name, (v * 1e4).round() / 1e4))
            })
            .collect()
    }

    fn shape(&self) -> Shape {
        let d = Shape::default();
        let get = |k: &str, d: f64| self.extra.get("shape").and_then(|s| s.get(k)).and_then(Value::as_f64).unwrap_or(d);
        let s = Shape { width: get("width", d.width), thickness: get("thickness", d.thickness), flat: get("flat", d.flat) };
        if s.valid() { s } else { d }
    }

    /// Whether a model keeps its shape: the thrown pillow, or the carried one.
    fn stiff(&self, mesh: &str) -> bool {
        STIFF.iter().any(|(name, key)| *name == mesh && self.extra.get(*key) == Some(&Value::Bool(true)))
    }

    fn reshape(&mut self, change: &Change, backup: impl Fn(&Container) -> Result<Container>) -> Result<()> {
        let (now, old) = (self.scales()?, self.shape());
        if change.scales.iter().any(|(k, _)| !now.iter().any(|n| n.0 == k)) {
            return fail("This mod has no pillow model that can be resized.");
        }
        let shape = change.shape.unwrap_or(old);
        let mut original = None;
        for (name, current) in now {
            let scale = change.scales.iter().find(|s| s.0 == name).map_or(current, |s| s.1);
            let before = self.stiff(name);
            let rigid = change.stiff.iter().find(|s| s.0 == name).map_or(before, |s| s.1);
            if (current - scale).abs() < 1e-3 && shape == old && rigid == before {
                continue;
            }
            let (Some(m), Some(i)) = (Mesh::get(name), self.meshes.iter().find(|m| m.0.name == name).map(|m| m.1)) else {
                continue;
            };
            let source = if self.store.plain(i) {
                if original.is_none() {
                    original = Some(backup(self)?);
                }
                match &original {
                    // The order of the files can differ.
                    Some(o) => o.store.read(o.meshes.iter().find(|x| x.0.name == name).ok_or_else(odd_mesh)?.1, usize::MAX)?,
                    None => return Err(no_backup()),
                }
            } else {
                self.store.read(i, usize::MAX)?
            };
            self.store.write(i, &m.change(&source, scale, shape, rigid)?)?;
            if let Some((_, key)) = STIFF.iter().find(|s| s.0 == name) {
                self.extra.insert((*key).into(), json!(rigid));
            }
            let scales = self.extra.entry("scales").or_insert_with(|| json!({}));
            if !scales.is_object() {
                *scales = json!({});
            }
            scales[name] = json!(scale);
        }
        self.extra.insert("shape".into(), shape_json(shape));
        Ok(())
    }

    /// Plain picture and the starting shape, on an unchanged pillow.
    fn make_plain(&mut self, backup: impl Fn(&Container) -> Result<Container>) -> Result<()> {
        self.set_first(&self.encode(&PLAIN.repeat(SIZE * SIZE))?)?;
        self.extra = Map::from_iter([("image".to_string(), json!("plain"))]);
        self.reshape(&Change { shape: Some(Shape::START), ..Change::default() }, backup)
    }

    /// Distance that puts a flipped pillow back at the same height.
    fn thickness(&self) -> Result<f64> {
        let (m, i) = self.meshes.iter().find(|(m, _)| m.name == "world").ok_or_else(odd_mesh)?;
        Ok(2.0 * m.read_bounds(&self.store.read(*i, m.bounds + 56)?)?[2])
    }
}

/// The files of a new pillow mod.
pub fn new_files() -> Result<(Vec<u8>, Vec<u8>)> {
    let mut c = Container::built_in()?;
    c.make_plain(|_| Container::built_in())?;
    c.files()
}

fn mip_bytes(size: usize) -> usize {
    (size / 4).max(1).pow(2) * 8
}

fn film_json(f: &Film) -> Value {
    json!({ "frames": f.frames(), "speed": (f.speed() as f64 * 1000.0).round() / 1000.0 })
}

fn shape_json(s: Shape) -> Value {
    json!({ "width": s.width, "thickness": s.thickness, "flat": s.flat })
}

/// A picture of the mod, by number, or a new one (RGB8, 1024x1024).
pub enum Picture {
    Keep(usize),
    New(Vec<u8>),
    /// A new one that moves.
    Film(Film),
    /// One of the mod that moves, at another speed.
    Speed(usize, f32),
}

/// What to change. `None` keeps the current value.
#[derive(Default)]
pub struct Change {
    /// All pictures the mod gets. With more than one, new bags show them in turn.
    pub pictures: Option<Vec<Picture>>,
    pub scales: Vec<(String, f64)>,
    pub shape: Option<Shape>,
    /// Models that keep their shape, or bend again: "world" and "worn".
    pub stiff: Vec<(&'static str, bool)>,
    pub random: Option<bool>,
    /// Front and back of the carried pillow face out in turn.
    pub random_worn: Option<bool>,
}

pub struct Mod {
    folder: PathBuf,
    backups: PathBuf,
    bases: Vec<PathBuf>,
}

fn bases(folder: &Path) -> Vec<PathBuf> {
    PLATFORMS.iter().map(|p| folder.join("Content/Paks").join(p).join(FILE)).filter(|p| p.is_file()).collect()
}

/// The mod's own folder, when `folder` is that folder or one above it.
pub fn locate(folder: &Path) -> Option<PathBuf> {
    if !bases(folder).is_empty() {
        return Some(folder.to_path_buf());
    }
    walk(folder, 7, &|p| p.file_name().is_some_and(|n| n == FILE))
        .iter()
        .filter_map(|p| p.ancestors().nth(4))
        .find(|p| !bases(p).is_empty())
        .map(Path::to_path_buf)
}

impl Mod {
    pub fn open(folder: &Path, backups: &Path) -> Result<Mod> {
        let bases = bases(folder);
        if bases.is_empty() {
            return fail("The BodyPillowLoot mod was not found in this folder.");
        }
        Ok(Mod { folder: folder.to_path_buf(), backups: backups.to_path_buf(), bases })
    }

    fn backup(&self, c: &Container) -> PathBuf {
        self.backups.join(c.identity()).join(FILE)
    }

    fn preserve(&self, c: &Container) -> Result<()> {
        if c.modified() { Ok(()) } else { keep(&self.backup(c), &c.store) }
    }

    fn original(&self, c: &Container) -> Result<Container> {
        let path = self.backup(c);
        if path.is_file() {
            return Container::load(&path);
        }
        // Our own pillow needs no backup.
        let own = Container::built_in()?;
        if own.identity() == c.identity() { Ok(own) } else { Err(no_backup()) }
    }

    pub fn state(&self) -> Result<Value> {
        let all = self.bases.iter().map(|b| Container::load(b)).collect::<Result<Vec<_>>>()?;
        let first = &all[0];
        let random = flip::installed(&self.folder);
        let mut plain = random != Some(true);
        let mut can_reset = true;
        for c in &all {
            plain &= c.more.is_empty()
                && c.first.is_none()
                && !c.turned
                && c.extra.get("image").is_some_and(|v| v == "plain")
                && c.shape() == Shape::START
                && !STIFF.iter().any(|s| c.stiff(s.0));
            plain &= c.scales()?.iter().all(|s| s.1 == 1.0);
            can_reset &= !c.modified() || self.original(c).is_ok();
        }
        let scales: Map<String, Value> = first.scales()?.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        Ok(json!({
            "folder": self.folder.display().to_string(),
            "isDefault": plain,
            "rigid": first.stiff("world"),
            "rigidWorn": first.stiff("worn"),
            "random": random,
            "randomWorn": random.map(|_| first.turned),
            "pictures": 1 + first.more.len(),
            "prints": (0..=first.more.len()).map(|n| first.print(n)).collect::<Result<Vec<_>>>()?,
            "films": (0..=first.more.len()).map(|n| Ok(first.film(n)?.map(|f| film_json(&f)))).collect::<Result<Vec<_>>>()?,
            "most": 1 + sets::MAX,
            "master": self.master(),
            "scales": scales,
            "shape": shape_json(first.shape()),
            "canReset": can_reset,
            "loader": base::loader(&self.folder),
        }))
    }

    /// Whether "Animated phone Master" is there. Pictures that move need it.
    fn master(&self) -> Option<bool> {
        let game = self.folder.ancestors().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("mods")))?.parent()?;
        phone::master(&game.join("Content").join("Paks"))
    }

    pub fn image(&self, n: usize) -> Result<Vec<u8>> {
        Container::load(&self.bases[0])?.image(n)
    }

    /// Width of the pages of a moving picture, and some of them. The program reads several at once.
    pub fn pages(&self, n: usize, pages: std::ops::Range<usize>) -> Result<(usize, Vec<Vec<u8>>)> {
        let film = Container::load(&self.bases[0])?.film(n)?.ok_or_else(odd_texture)?;
        let end = pages.end.min(film.frames());
        Ok((film.width(), (pages.start..end).map(|p| film.page(p)).collect::<Result<_>>()?))
    }

    /// The preview model, taken from the user's own copy of the mod: counts, then position,
    /// normal and UV per point, then the triangle list.
    pub fn preview(&self, shape: Shape) -> Result<Vec<u8>> {
        let mut c = Container::load(&self.bases[0])?;
        let &(m, i) = c.meshes.first().ok_or_else(odd_mesh)?;
        if c.store.plain(i) {
            c = self.original(&c)?;
        }
        let i = c.meshes.iter().find(|x| x.0.name == m.name).ok_or_else(odd_mesh)?.1;
        let p = m.parse(&c.store.read(i, usize::MAX)?)?;
        let points: Vec<V3> = p.points.iter().map(|v| v.map(|x| x / m.half)).collect();
        let (points, normals) = deform(&points, p.frame[1..].to_vec(), &p.uv, &p.triangles, shape);
        let mut out = [(VERTICES as u32).to_le_bytes(), (INDICES as u32).to_le_bytes()].concat();
        for k in 0..VERTICES {
            for v in points[k].iter().chain(&normals[0][k]).chain(&p.uv[k]) {
                out.extend((*v as f32).to_le_bytes());
            }
        }
        out.extend(p.triangles.iter().flatten().flat_map(|i| (*i as u16).to_le_bytes()));
        Ok(out)
    }

    pub fn apply(&self, change: &Change) -> Result<()> {
        if change.scales.iter().any(|s| !(0.5..=2.0).contains(&s.1)) {
            return fail("The pillow size must be between 50% and 200%.");
        }
        if change.shape.is_some_and(|s| !s.valid()) {
            return fail("The pillow shape is out of range.");
        }
        let mut files = Vec::new();
        let mut scripted = false; // a script has to choose the picture
        for base in &self.bases {
            let mut c = Container::load(base)?;
            self.preserve(&c)?;
            if let Some(list) = &change.pictures {
                c.set_pictures(list)?;
            }
            if let Some(turned) = change.random_worn.filter(|t| *t != c.turned) {
                let origin = c.identity();
                c.extra.insert("origin".into(), json!(origin));
                c.turned = turned;
            }
            scripted |= c.turned || !c.more.is_empty();
            c.reshape(change, |c| self.original(c))?;
            let (toc, cas) = c.files()?;
            files.extend(pair(base, toc, cas));
        }
        let random = change.random.or(flip::installed(&self.folder)).unwrap_or(false);
        if random || scripted {
            flip::check(&self.folder)?;
        }
        commit(&files)?;
        if scripted {
            flip::install_pictures(&self.folder)?;
        } else {
            flip::remove_pictures(&self.folder)?;
        }
        if random {
            // The thickness may have changed, so the script is written again every time.
            flip::install(&self.folder, Container::load(&self.bases[0])?.thickness()?)
        } else {
            flip::remove(&self.folder)
        }
    }

    /// Plain picture, starting shape, original size. Starts from the backup, so nothing older is left.
    pub fn reset(&self) -> Result<()> {
        let mut files = Vec::new();
        for base in &self.bases {
            let mut c = Container::load(base)?;
            self.preserve(&c)?;
            if c.modified() {
                c = self.original(&c)?;
            }
            c.make_plain(|c| self.original(c))?;
            let (toc, cas) = c.files()?;
            files.extend(pair(base, toc, cas));
        }
        commit(&files)?;
        flip::remove_pictures(&self.folder)?;
        flip::remove(&self.folder)
    }
}
