//! Animated phone screen mods: four screens, playback speed, frame count and the smudge effect.
use crate::bc1;
use crate::error::{Error, Result, err, fail};
use crate::flip;
use crate::iostore::{Store, commit, f32_at, find, has_ext, keep, packages, pair, u32_at, u64_at, walk};
use crate::phone_new;
use crate::zen::wide;
use rayon::prelude::*;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const ATLAS: [u8; 8] = [0x25, 0x65, 0xb1, 0x82, 0x35, 0x48, 0xc6, 0xb0]; // PGST_atlas
const SCREEN: [u8; 8] = [0x82, 0x23, 0x57, 0xe9, 0x02, 0x8c, 0xf3, 0x67]; // MI_PlayerPhoneScreen
const MASTER: [u8; 8] = [0x4d, 0xa2, 0xab, 0x7c, 0xb7, 0xc4, 0x65, 0xb1]; // MM_AnimatedPhone
pub const CELL_W: usize = 256;
pub const CELL_H: usize = 512;
const GW: usize = CELL_W / 4;
const GH: usize = CELL_H / 4;
/// Start, in progress, success, failure.
pub const SCREENS: usize = 4;
/// Frames, and how many frames are in a row and a column of the atlas. A frame is 2x2 cells.
/// 128 frames make 8192x8192 pixels; graphics cards take no more than 16384 on a side.
const LAYOUTS: [(usize, usize, usize); 7] =
    [(12, 4, 3), (24, 8, 3), (32, 8, 4), (48, 8, 6), (64, 8, 8), (96, 16, 6), (128, 16, 8)];
pub const MAX_FRAMES: usize = LAYOUTS[LAYOUTS.len() - 1].0;
/// Cells in a row of the pictures exchanged with the page.
pub const SHEET: usize = 32;
const GLOSS: f32 = 3.0;
/// How dull the surface is without smudges. The picture glows only at 30% and the rest is reflected
/// light, so with 0, a mirror, it is nearly black in dark places.
pub const DULL: f32 = 0.9;
const SAMPLE_SPEED: f32 = 0.5;
const PARAMS: [&str; 6] = ["Columns", "Frames", "RefractionDepthBias", "ReplaySpeed", "Roughtness", "Rows"];

/// Most picture sets in one mod. With 128 frames each takes 32 to 64 MB of graphics memory.
pub const SETS: usize = 6;

pub type Picture = Vec<u8>; // RGB8, CELL_W x CELL_H

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Dxt1,
    Dxt5,
}

impl Format {
    fn name(self) -> &'static [u8; 8] {
        if self == Format::Dxt1 { b"PF_DXT1\0" } else { b"PF_DXT5\0" }
    }
    /// CityHash64 of the name.
    fn hash(self) -> [u8; 8] {
        if self == Format::Dxt1 {
            [0x0b, 0xd9, 0xf9, 0x41, 0xde, 0xf2, 0x84, 0xdf]
        } else {
            [0x6b, 0x68, 0x00, 0x1a, 0x31, 0x3c, 0x40, 0x47]
        }
    }
    fn unit(self) -> usize {
        if self == Format::Dxt1 { 8 } else { 16 }
    }
}

fn odd_image() -> Error {
    err("The phone picture in this mod has an unsupported size or format.")
}
fn odd_settings() -> Error {
    err("The playback settings in this mod are not supported.")
}

#[derive(Clone, Copy)]
enum Param {
    /// The number is stored here.
    At(usize),
    /// The number is zero and left out; its tag starts here.
    Zero(usize),
    Missing,
}

/// Whether the mod with the material is in a `Paks` folder. `None` when there is no such folder.
pub fn master(paks: &Path) -> Option<bool> {
    // The game's own files sit directly in Paks and are not looked at.
    let mods = std::fs::read_dir(paks).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    Some(mods.into_iter().any(|d| !walk(&d, 6, &|p| has_ext(p, "utoc") && packages(p).contains(&MASTER)).is_empty()))
}

struct Container {
    store: Store,
    atlas_id: usize,
    screen_id: usize,
    atlas: Vec<u8>,
    screen: Vec<u8>,
    params: [Param; 6],
    // Places inside the atlas asset.
    head: usize,
    exports: usize,
    name: usize,
    start: usize,
    format: Format,
    cols: usize,
    frames: usize,
}

fn put(b: &mut [u8], at: usize, v: &[u8]) {
    b[at..at + v.len()].copy_from_slice(v);
}

impl Container {
    fn load(base: &Path) -> Result<Container> {
        Self::parsed(Store::load(base)?, 0)
    }

    /// An empty set, to be filled.
    fn blank(set: usize, sets: usize) -> Result<Container> {
        let mut c = Self::empty()?;
        (c.atlas, c.screen) = (phone_new::atlas(set), phone_new::screen(set, sets));
        c.find_params()?;
        c.parse()?;
        Ok(c)
    }

    fn empty() -> Result<Container> {
        let (toc, cas) = phone_new::files();
        Self::parsed(Store::new(toc, cas)?, 0)
    }

    /// How many picture sets there are. Only mods made by this tool have more than one.
    fn sets(store: &Store) -> usize {
        let has = |path: &str| (0..store.count).any(|i| store.id(i)[..8] == wide(path).to_le_bytes());
        if store.container == phone_new::id() {
            (0..SETS).take_while(|n| has(&phone_new::paths(*n)[1])).count().max(1)
        } else {
            1
        }
    }

    /// The mod made by this tool, with the sample pictures.
    fn sample() -> Result<Container> {
        let mut c = Self::empty()?;
        c.fill()?;
        Ok(c)
    }

    fn fill(&mut self) -> Result<()> {
        self.build(&samples()?, 24, false)?;
        self.set_speed(SAMPLE_SPEED)
    }

    /// Whether this tool made the mod. It can be made again, so it needs no backup.
    fn own(&self) -> bool {
        self.store.container == phone_new::id()
    }

    fn parsed(store: Store, set: usize) -> Result<Container> {
        let [atlas, screen] = if set == 0 { [ATLAS, SCREEN] } else { phone_new::paths(set).map(|p| wide(&p).to_le_bytes()) };
        let chunk = |package: [u8; 8]| (0..store.count).rev().find(|i| store.id(*i)[..8] == package && store.id(*i)[11] == 1);
        let (Some(atlas_id), Some(screen_id)) = (chunk(atlas), chunk(screen)) else {
            return fail("This phone screen mod is not supported.");
        };
        let (atlas, screen) = (store.read(atlas_id, usize::MAX)?, store.read(screen_id, usize::MAX)?);
        let mut c = Container {
            store,
            atlas_id,
            screen_id,
            atlas,
            screen,
            params: [Param::Missing; 6],
            head: 0,
            exports: 0,
            name: 0,
            start: 0,
            format: Format::Dxt1,
            cols: 0,
            frames: 0,
        };
        c.find_params()?;
        c.parse()?;
        Ok(c)
    }

    fn parse(&mut self) -> Result<()> {
        let (w, h) = self.parse_atlas().ok_or_else(odd_image)?;
        let n = |k| self.param(k) as usize;
        let (cols, rows, frames) = (n("Columns"), n("Rows"), n("Frames"));
        if !LAYOUTS.contains(&(frames, cols, rows)) || (w, h) != (cols * 2 * CELL_W, rows * 2 * CELL_H) {
            return fail("The frame layout in this mod is not supported.");
        }
        (self.cols, self.frames) = (cols, frames);
        Ok(())
    }

    fn parse_atlas(&mut self) -> Option<(usize, usize)> {
        let b = &self.atlas;
        let (head, exports) = (u32_at(b, 4)? as usize, u32_at(b, 32)? as usize);
        let name = find(b, b"PF_DXT", 0)?;
        let label = b.get(head + 93..head + 101)?;
        let format = [Format::Dxt1, Format::Dxt5].into_iter().find(|f| label == f.name())?;
        let (w, h) = (u32_at(b, head + 77)?, u32_at(b, head + 81)?);
        let size = w as usize * h as usize * format.unit() / 16;
        let start = head + 113;
        let end = b.len().checked_sub(28)?;
        let same = |at| Some((u32_at(b, at)?, u32_at(b, at + 4)?) == (w, h));
        let ok = b.get(76..84)? == format.hash()
            && b.get(name..name + 7)? == &format.name()[..7]
            && same(head + 4)?
            && same(end)?
            && u64_at(b, head + 53)? == size as u64 + 76
            && u64_at(b, exports.checked_sub(40)?)? == size as u64
            && u64_at(b, exports + 8)? == size as u64 + 137
            && end == start + size;
        if !ok {
            return None;
        }
        (self.head, self.exports, self.name, self.start, self.format) = (head, exports, name, start, format);
        Some((w as usize, h as usize))
    }

    /// Finds the material's numbers. They are numbered in the order of their names, after the atlas.
    fn find_params(&mut self) -> Result<()> {
        let b = &self.screen;
        if find(b, PARAMS.concat().as_bytes(), 0).is_none() {
            return Err(odd_settings());
        }
        for n in 0..PARAMS.len() {
            let key = [&[0, 7, n as u8 + 1, 0, 0, 0, 0, 0, 0, 0, 2][..], &[0xff; 4]].concat();
            self.params[n] = match find(b, &key, 0) {
                Some(at) if find(b, &key, at + 1).is_none() => {
                    if b[..at].ends_with(&[0, 7]) {
                        Param::At(at + key.len())
                    } else if b[..at].ends_with(&[0x80, 7, 2]) {
                        Param::Zero(at - 3)
                    } else {
                        Param::Missing
                    }
                }
                _ => Param::Missing,
            };
        }
        if [0, 1, 3, 5].iter().all(|n| matches!(self.params[*n], Param::At(_))) { Ok(()) } else { Err(odd_settings()) }
    }

    fn param(&self, name: &str) -> f32 {
        match PARAMS.iter().position(|p| *p == name).map(|n| self.params[n]) {
            Some(Param::At(at)) => f32_at(&self.screen, at).unwrap_or(0.0),
            _ => 0.0,
        }
    }

    fn set_param(&mut self, name: &str, value: f32) -> Result<()> {
        let n = PARAMS.iter().position(|p| *p == name).ok_or_else(odd_settings)?;
        match self.params[n] {
            Param::Missing => return Err(odd_settings()),
            Param::Zero(_) if value == 0.0 => {}
            Param::Zero(at) => {
                // Writing out a number that was left out makes the asset three bytes longer.
                let size = u32_at(&self.screen, 32).ok_or_else(odd_settings)? as usize + 8;
                let total = u64_at(&self.screen, size).ok_or_else(odd_settings)? + 3;
                self.screen.splice(at..at + 3, [0, 7]);
                let at = at + 2 + 15;
                self.screen.splice(at..at, value.to_le_bytes());
                put(&mut self.screen, size, &total.to_le_bytes());
            }
            Param::At(at) => put(&mut self.screen, at, &value.to_le_bytes()),
        }
        self.find_params()
    }

    fn set_speed(&mut self, value: f32) -> Result<()> {
        if !(0.1..=10.0).contains(&value) {
            return fail("The playback speed is out of range.");
        }
        self.set_param("ReplaySpeed", value)
    }

    fn settings(&self) -> Value {
        let speed = (self.param("ReplaySpeed") as f64 * 1000.0).round() / 1000.0;
        let print = blake3::hash(&self.atlas[self.start..self.atlas.len() - 28]).to_hex()[..32].to_string();
        json!({ "speed": speed, "frames": self.frames, "gloss": self.gloss(), "print": print })
    }

    fn gloss(&self) -> bool {
        self.format == Format::Dxt5
    }

    fn modified(&self) -> bool {
        self.store.plain(self.atlas_id)
    }

    /// Names the original this file came from, using only the chunks that never change.
    fn identity(&self) -> String {
        let mut b = self.store.container.to_le_bytes().to_vec();
        for i in (0..self.store.count).filter(|i| ![self.atlas_id, self.screen_id].contains(i)) {
            b.extend(self.store.hash(i));
        }
        blake3::hash(&b).to_hex()[..16].to_string()
    }

    /// Block offset of one row of a cell.
    fn row(cols: usize, frame: usize, screen: usize, y: usize) -> usize {
        ((frame / cols * 2 + screen / 2) * GH + y) * cols * 2 * GW + (frame % cols * 2 + screen % 2) * GW
    }

    /// The colour blocks of one cell, without alpha.
    fn cell(&self, frame: usize, screen: usize) -> Vec<u8> {
        let unit = self.format.unit();
        let mut out = Vec::with_capacity(GW * GH * 8);
        for y in 0..GH {
            let at = self.start + Self::row(self.cols, frame, screen, y) * unit;
            for b in self.atlas[at..at + GW * unit].chunks_exact(unit) {
                out.extend(&b[unit - 8..]);
            }
        }
        out
    }

    /// Every frame of every screen, `SHEET` in a row. A still screen has one frame.
    fn sheet(&self) -> ([u8; SCREENS], usize, Vec<u8>) {
        let (mut counts, mut cells) = ([0; SCREENS], Vec::new());
        for s in 0..SCREENS {
            let mut own: Vec<_> = (0..self.frames).map(|f| self.cell(f, s)).collect();
            if own.iter().all(|c| *c == own[0]) {
                own.truncate(1);
            }
            counts[s] = own.len() as u8;
            cells.extend(own);
        }
        let height = cells.len().div_ceil(SHEET) * CELL_H;
        let mut out = vec![0; SHEET * CELL_W * height * 3];
        let pictures: Vec<_> = cells.par_iter().map(|c| bc1::decode(c, CELL_W, CELL_H)).collect();
        for (n, p) in pictures.iter().enumerate() {
            for (y, line) in p.chunks_exact(CELL_W * 3).enumerate() {
                let at = ((n / SHEET * CELL_H + y) * SHEET + n % SHEET) * CELL_W * 3;
                put(&mut out, at, line);
            }
        }
        (counts, height, out)
    }

    /// Puts new pictures in. Screens without pictures keep what they have.
    fn build(&mut self, screens: &[Option<Vec<Picture>>; SCREENS], frames: usize, gloss: bool) -> Result<()> {
        let layout = LAYOUTS.iter().find(|l| l.0 == frames);
        let Some(&(_, cols, rows)) = layout.filter(|_| frames == self.frames || screens.iter().all(Option::is_some)) else {
            return fail("Changing the frame count needs all four screens.");
        };
        if screens.iter().flatten().any(|p| p.len() != 1 && p.len() != frames) {
            return fail("A screen has the wrong number of frames.");
        }
        // The same picture is often used many times, so each one is encoded once.
        let mut fresh: Vec<&Picture> = screens.iter().flatten().flatten().collect();
        fresh.sort_unstable();
        fresh.dedup();
        let packed: HashMap<&Picture, Vec<u8>> =
            fresh.into_par_iter().map(|p| (p, bc1::encode_rgb8(p, CELL_W, CELL_H))).collect();

        let format = if gloss { Format::Dxt5 } else { Format::Dxt1 };
        let unit = format.unit();
        let mut px = vec![0; cols * rows * 4 * GW * GH * unit];
        let alpha = if gloss { bc1::encode_alpha(&smudge()?, CELL_W, CELL_H) } else { Vec::new() };
        for (s, pictures) in screens.iter().enumerate() {
            for f in 0..frames {
                let kept;
                let blocks = match pictures {
                    Some(p) => packed.get(&p[f % p.len()]).ok_or_else(odd_image)?,
                    None => {
                        let old = self.cell(f, s);
                        // DXT5 has no three-colour blocks, so cells that use them are encoded again.
                        let three =
                            |b: &[u8]| u16::from_le_bytes([b[0], b[1]]) <= u16::from_le_bytes([b[2], b[3]]) && b[4..] != [0; 4];
                        kept = if gloss && old.chunks_exact(8).any(three) {
                            bc1::encode_rgb8(&bc1::decode(&old, CELL_W, CELL_H), CELL_W, CELL_H)
                        } else {
                            old
                        };
                        &kept
                    }
                };
                for (n, b) in blocks.chunks_exact(8).enumerate() {
                    let at = (Self::row(cols, f, s, n / GW) + n % GW) * unit;
                    if gloss {
                        put(&mut px, at, &alpha[n]);
                    }
                    put(&mut px, at + unit - 8, b);
                }
            }
        }
        self.replace(&px, cols, rows, format);
        for (k, v) in [("Columns", cols), ("Rows", rows), ("Frames", frames)] {
            self.set_param(k, v as f32)?;
        }
        if !gloss || [0.0, DULL].contains(&self.param("Roughtness")) {
            self.set_param("Roughtness", if gloss { GLOSS } else { DULL })?;
        }
        self.parse()
    }

    /// Writes the texture and every place that repeats its size or format.
    fn replace(&mut self, px: &[u8], cols: usize, rows: usize, format: Format) {
        let (head, n) = (self.head, px.len() as u64);
        let size = [((cols * 2 * CELL_W) as u32).to_le_bytes(), ((rows * 2 * CELL_H) as u32).to_le_bytes()].concat();
        let tail = self.atlas[self.atlas.len() - 20..].to_vec();
        let b = &mut self.atlas;
        b.truncate(self.start);
        put(b, 76, &format.hash());
        put(b, self.name, &format.name()[..7]);
        put(b, head + 93, format.name());
        put(b, head + 4, &size);
        put(b, head + 77, &size);
        put(b, head + 53, &(n + 76).to_le_bytes());
        put(b, self.exports - 40, &n.to_le_bytes());
        put(b, self.exports + 8, &(n + 137).to_le_bytes());
        b.extend(px);
        b.extend(size);
        b.extend(tail);
    }

    fn files(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        self.store.rebuild(|i| {
            if i == self.atlas_id {
                Ok(self.atlas.clone())
            } else if i == self.screen_id {
                Ok(self.screen.clone())
            } else {
                self.store.read(i, usize::MAX)
            }
        })
    }
}

fn asset(bytes: &[u8]) -> Result<image::DynamicImage> {
    image::load_from_memory(bytes).map_err(|e| err(format!("Could not read a built-in picture: {e}")))
}

/// Finger marks on the glass; brighter scatters more light.
pub fn smudge() -> Result<Vec<u8>> {
    Ok(asset(include_bytes!("../assets/smudge.png"))?.into_luma8().into_raw())
}

/// The built-in sample: one row per screen, one column per frame.
fn samples() -> Result<[Option<Vec<Picture>>; SCREENS]> {
    let sheet = asset(include_bytes!("../assets/sample.webp"))?.into_rgb8();
    let cell = |f: usize, s: usize| {
        image::imageops::crop_imm(&sheet, (f * CELL_W) as u32, (s * CELL_H) as u32, CELL_W as u32, CELL_H as u32)
    };
    Ok(std::array::from_fn(|s| Some((0..sheet.width() as usize / CELL_W).map(|f| cell(f, s).to_image().into_raw()).collect())))
}

/// Phone screen mods below a folder, whatever their files are called.
fn search(folder: &Path) -> Vec<PathBuf> {
    walk(folder, 6, &|p| has_ext(p, "utoc") && packages(p).contains(&ATLAS))
}

/// The folder of the first phone screen mod below `folder`.
pub fn locate(folder: &Path) -> Option<PathBuf> {
    search(folder).first().and_then(|p| p.parent()).map(Path::to_path_buf)
}

/// Adds a new phone screen mod with the sample pictures to the game.
pub fn install(game: &Path) -> Result<PathBuf> {
    let (toc, cas) = Container::sample()?.files()?;
    phone_new::install(game, toc, cas)
}

/// A picture set on its own, ready to be put anywhere in the list.
struct Set {
    px: Vec<u8>,
    layout: (usize, usize, usize),
    format: Format,
    speed: f32,
}

impl Set {
    fn of(c: &Container) -> Result<Set> {
        let layout = *LAYOUTS.iter().find(|l| l.0 == c.frames).ok_or_else(odd_image)?;
        let px = c.atlas[c.start..c.atlas.len() - 28].to_vec();
        Ok(Set { px, layout, format: c.format, speed: c.param("ReplaySpeed") })
    }

    /// Picture and settings files for one place in the list.
    fn files(&self, set: usize, sets: usize) -> Result<(Vec<u8>, Vec<u8>)> {
        let mut c = Container::blank(set, sets)?;
        let (frames, cols, rows) = self.layout;
        c.replace(&self.px, cols, rows, self.format);
        let gloss = if self.format == Format::Dxt5 { GLOSS } else { DULL };
        for (k, v) in [("Columns", cols as f32), ("Rows", rows as f32), ("Frames", frames as f32), ("Roughtness", gloss)] {
            c.set_param(k, v)?;
        }
        c.set_speed(self.speed)?;
        c.parse()?;
        Ok((c.atlas, c.screen))
    }
}

/// A set that was edited but is not in the mod yet.
pub struct Draft(Inner);
enum Inner {
    Own(Set),
    /// A mod of someone else keeps its other files.
    Other(Box<Container>),
}

/// One set of the finished mod: one it already has, or a draft.
pub enum Pick {
    Keep(usize),
    Draft(usize),
}

pub struct Mod {
    base: PathBuf,
    backups: PathBuf,
}

impl Mod {
    pub fn open(folder: &Path, backups: &Path) -> Result<Mod> {
        let mut found = search(folder);
        if found.len() > 1 {
            return fail("There are several phone screen mods here. Please choose the folder of the one to change.");
        }
        let Some(base) = found.pop() else {
            return fail("No animated phone screen mod was found in this folder.");
        };
        Ok(Mod { base, backups: backups.to_path_buf() })
    }

    fn backup(&self, c: &Container) -> PathBuf {
        self.backups.join(c.identity()).join("original.utoc")
    }

    /// Whether the mod that draws the animation is installed. Unknown outside the game folder.
    fn master(&self) -> Option<bool> {
        master(self.base.ancestors().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("paks")))?)
    }

    pub fn state(&self) -> Result<Value> {
        let store = Store::load(&self.base)?;
        let count = Container::sets(&store);
        let c = Container::parsed(store, 0)?;
        let shiny = |c: &Container| !c.gloss() && c.param("Roughtness") == 0.0;
        let (mut sets, mut mirror) = (vec![c.settings()], shiny(&c));
        for n in 1..count {
            let c = self.set(n)?;
            mirror |= shiny(&c);
            sets.push(c.settings());
        }
        let folder = self.base.parent().unwrap_or(&self.base);
        Ok(json!({
            "sets": sets,
            "most": if c.own() { SETS } else { 1 },
            "ue4ss": flip::ready(folder),
            "folder": folder.display().to_string(),
            "speed": c.settings()["speed"],
            "frames": c.frames,
            "gloss": c.gloss(),
            "own": c.own(),
            "mirror": c.own() && mirror, // made by an older version; applying again makes it dull
            "canReset": c.own() || !c.modified() || self.backup(&c).is_file(),
            "master": self.master(),
        }))
    }

    fn set(&self, n: usize) -> Result<Container> {
        Container::parsed(Store::load(&self.base)?, n)
    }

    pub fn sheet(&self, set: usize) -> Result<([u8; SCREENS], usize, Vec<u8>)> {
        Ok(self.set(set)?.sheet())
    }

    /// First frame of the start screen.
    pub fn thumb(&self, set: usize) -> Result<Picture> {
        Ok(bc1::decode(&self.set(set)?.cell(0, 0), CELL_W, CELL_H))
    }

    fn preserve(&self, c: &Container) -> Result<PathBuf> {
        let to = self.backup(c);
        if !c.own() && !c.modified() {
            keep(&to, &c.store)?;
        }
        Ok(to)
    }

    fn save(&self, c: &Container) -> Result<()> {
        let (toc, cas) = c.files()?;
        commit(&pair(&self.base, toc, cas))
    }

    /// Changes the first set and keeps the others.
    pub fn apply(&self, screens: &[Option<Vec<Picture>>; SCREENS], speed: f32, frames: usize, gloss: bool) -> Result<()> {
        let draft = self.draft(Some(0), screens, speed, frames, gloss)?;
        let picks: Vec<_> = (0..self.count()?).map(|n| if n == 0 { Pick::Draft(0) } else { Pick::Keep(n) }).collect();
        self.commit(&picks, &[draft])
    }

    fn count(&self) -> Result<usize> {
        Ok(Container::sets(&Store::load(&self.base)?))
    }

    /// Edits a set of the mod, or makes a new one from four screens. Nothing is written.
    pub fn draft(
        &self,
        from: Option<usize>,
        screens: &[Option<Vec<Picture>>; SCREENS],
        speed: f32,
        frames: usize,
        gloss: bool,
    ) -> Result<Draft> {
        let mut c = match from {
            Some(n) => self.set(n)?,
            None if screens.iter().all(Option::is_some) => Container::empty()?,
            None => return fail("A new set needs all four screens."),
        };
        if screens.iter().any(Option::is_some) || frames != c.frames || gloss != c.gloss() {
            c.build(screens, frames, gloss)?;
        }
        c.set_speed(speed)?;
        Ok(Draft(if c.own() { Inner::Own(Set::of(&c)?) } else { Inner::Other(Box::new(c)) }))
    }

    /// Writes the mod with these sets, in this order.
    pub fn commit(&self, picks: &[Pick], drafts: &[Draft]) -> Result<()> {
        let draft = |n: usize| drafts.get(n).ok_or_else(odd_image);
        let now = Container::load(&self.base)?;
        if !now.own() {
            let [Pick::Draft(n)] = picks else { return fail("Only your own phone mod can have several sets.") };
            let Inner::Other(c) = &draft(*n)?.0 else { return Err(odd_image()) };
            self.preserve(&now)?;
            return self.save(c);
        }
        if picks.is_empty() || picks.len() > SETS {
            return fail(format!("A phone mod can have 1 to {SETS} sets."));
        }
        let folder = self.base.parent().unwrap_or(&self.base);
        if picks.len() > 1 && flip::ready(folder) != Some(true) {
            return fail("UE4SS was not found in the game folder, so only one set can be shown.");
        }
        let mut files = Vec::new();
        for (n, pick) in picks.iter().enumerate() {
            files.push(match pick {
                Pick::Keep(k) => Set::of(&self.set(*k)?)?.files(n, picks.len())?,
                Pick::Draft(k) => match &draft(*k)?.0 {
                    Inner::Own(set) => set.files(n, picks.len())?,
                    Inner::Other(_) => return Err(odd_image()),
                },
            });
        }
        let (toc, cas) = phone_new::pack(files);
        commit(&pair(&self.base, toc, cas))?;
        if picks.len() > 1 { flip::install_phone(folder) } else { flip::remove_phone(folder) }
    }

    /// Puts the built-in sample into the original file.
    pub fn reset(&self) -> Result<()> {
        let now = Container::load(&self.base)?;
        if now.own() {
            self.save(&Container::sample()?)?;
            return flip::remove_phone(self.base.parent().unwrap_or(&self.base));
        }
        let from = self.preserve(&now)?;
        if !from.is_file() {
            return fail("There is no backup of the original mod. Please download and install the mod again.");
        }
        let mut c = Container::load(&from)?;
        c.fill()?;
        self.save(&c)
    }
}
