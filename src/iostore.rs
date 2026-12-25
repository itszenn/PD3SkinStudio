//! The parts of a packaged mod (.utoc table + .ucas data) that both editors need.
use crate::error::{Error, Result, err, fail, read_failed, write_failed};
use crate::kraken;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const BLOCK: usize = 65536;
const MAGIC: &[u8] = b"-==--==--==--==-";
const HEAD: usize = 144;

pub fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}
pub fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}
pub fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    u32_at(b, at).map(f32::from_bits)
}
fn uint(b: &[u8]) -> usize {
    b.iter().rev().fold(0, |v, x| v << 8 | *x as usize)
}
fn uint_be(b: &[u8]) -> usize {
    b.iter().fold(0, |v, x| v << 8 | *x as usize)
}
pub fn find(b: &[u8], key: &[u8], from: usize) -> Option<usize> {
    b.get(from..)?.windows(key.len()).position(|w| w == key).map(|p| p + from)
}

pub struct Block {
    pub at: usize,
    pub packed: usize,
    pub raw: usize,
    pub method: u8,
}

pub struct Store {
    pub toc: Vec<u8>,
    pub cas: Vec<u8>,
    pub count: usize,
    pub container: u64,
    spans: usize,
    pub blocks: usize,
    nblocks: usize,
    metas: usize,
}

fn unsupported() -> Error {
    err("This version of the mod file is not supported.")
}
fn damaged() -> Error {
    err("The mod files are damaged.")
}

impl Store {
    pub fn new(toc: Vec<u8>, cas: Vec<u8>) -> Result<Store> {
        if toc.len() < HEAD || &toc[..16] != MAGIC {
            return fail("The mod's .utoc file is not valid.");
        }
        let n = |k: usize| uint(&toc[20 + 4 * k..24 + 4 * k]);
        let (count, nblocks) = (n(1), n(2));
        // Encrypted (2) and signed (4) containers cannot be rewritten.
        if toc[16] != 8 || n(0) != HEAD || n(3) != 12 || n(6) != BLOCK || n(8) != 1 || toc[80] & 6 != 0 {
            return Err(unsupported());
        }
        let (seeds, loose) = (uint(&toc[84..88]), uint(&toc[96..100]));
        let spans = HEAD + 12 * count;
        let blocks = spans + 10 * count + 4 * (seeds + loose);
        let metas = blocks + 12 * nblocks + n(4) * n(5) + n(7);
        if metas + 24 * count > toc.len() {
            return Err(damaged());
        }
        let container = u64_at(&toc, 56).ok_or_else(damaged)?;
        Ok(Store { toc, cas, count, container, spans, blocks, nblocks, metas })
    }

    pub fn load(base: &Path) -> Result<Store> {
        let read = |ext| fs::read(base.with_extension(ext)).map_err(|e| read_failed(&e));
        Store::new(read("utoc")?, read("ucas")?)
    }

    pub fn id(&self, i: usize) -> &[u8] {
        &self.toc[HEAD + 12 * i..HEAD + 12 * i + 12]
    }

    /// First block, one past the last block, and size in bytes.
    pub fn span(&self, i: usize) -> (usize, usize, usize) {
        let e = &self.toc[self.spans + 10 * i..self.spans + 10 * i + 10];
        let (at, size) = (uint_be(&e[..5]), uint_be(&e[5..]));
        (at / BLOCK, (at + size).div_ceil(BLOCK), size)
    }

    pub fn block(&self, k: usize) -> Result<Block> {
        if k >= self.nblocks {
            return Err(damaged());
        }
        let e = &self.toc[self.blocks + 12 * k..self.blocks + 12 * k + 12];
        Ok(Block { at: uint(&e[..5]), packed: uint(&e[5..8]), raw: uint(&e[8..11]), method: e[11] })
    }

    /// True once this tool has replaced the chunk: it always stores without compression.
    pub fn plain(&self, i: usize) -> bool {
        self.block(self.span(i).0).is_ok_and(|b| b.method == 0)
    }

    /// Reads a chunk, or only the blocks that hold its first `limit` bytes.
    pub fn read(&self, i: usize, limit: usize) -> Result<Vec<u8>> {
        let (first, last, size) = self.span(i);
        let size = size.min(limit.div_ceil(BLOCK).saturating_mul(BLOCK));
        let mut out = Vec::new();
        for k in first..last.min(first + size.div_ceil(BLOCK)) {
            let b = self.block(k)?;
            let part = self.cas.get(b.at..b.at + b.packed).ok_or_else(damaged)?;
            if b.method == 0 {
                out.extend(part.get(..b.raw).ok_or_else(damaged)?);
            } else {
                out.extend(kraken::decompress(part, b.raw).ok_or_else(|| err("Could not decompress the mod files."))?);
            }
        }
        out.truncate(size);
        if out.len() < size { Err(damaged()) } else { Ok(out) }
    }

    pub fn hash(&self, i: usize) -> &[u8] {
        &self.toc[self.metas + 24 * i..self.metas + 24 * i + 20]
    }

    fn seal(meta: &mut [u8], data: &[u8]) {
        meta[..20].copy_from_slice(&blake3::hash(data).as_bytes()[..20]);
        meta[20] &= !1; // no longer compressed
    }

    fn entry(at: usize, size: usize) -> [u8; 12] {
        let mut e = [0; 12];
        e[..5].copy_from_slice(&at.to_le_bytes()[..5]);
        e[5..8].copy_from_slice(&size.to_le_bytes()[..3]);
        e[8..11].copy_from_slice(&size.to_le_bytes()[..3]);
        e
    }

    /// Replaces a chunk with data of the same size. The rest of both files stays as it is.
    pub fn write(&mut self, i: usize, data: &[u8]) -> Result<()> {
        let (first, last, size) = self.span(i);
        if data.len() != size {
            return Err(damaged());
        }
        for (part, k) in data.chunks(BLOCK).zip(first..last) {
            let b = self.block(k)?;
            if b.raw != part.len() {
                return Err(damaged());
            }
            let mut at = b.at;
            if b.method != 0 || b.packed != b.raw {
                self.cas.resize(self.cas.len().next_multiple_of(2048), 0);
                at = self.cas.len();
                self.cas.extend(part);
                self.cas.resize(self.cas.len().next_multiple_of(16), 0);
            } else {
                self.cas.get_mut(at..at + b.raw).ok_or_else(damaged)?.copy_from_slice(part);
            }
            let p = self.blocks + 12 * k;
            self.toc[p..p + 12].copy_from_slice(&Self::entry(at, part.len()));
        }
        let p = self.metas + 24 * i;
        Self::seal(&mut self.toc[p..p + 24], data);
        Ok(())
    }

    /// Writes every chunk again without compression, so sizes may change and saving twice adds nothing.
    pub fn rebuild(&self, chunk: impl Fn(usize) -> Result<Vec<u8>>) -> Result<(Vec<u8>, Vec<u8>)> {
        let (mut spans, mut metas) = (vec![0; 10 * self.count], self.toc[self.metas..].to_vec());
        let (mut blocks, mut cas) = (Vec::new(), Vec::new());
        let mut order: Vec<usize> = (0..self.count).collect();
        order.sort_by_key(|i| self.span(*i));
        for i in order {
            let data = chunk(i)?;
            let at = blocks.len() / 12 * BLOCK;
            spans[10 * i..10 * i + 5].copy_from_slice(&(at as u64).to_be_bytes()[3..]);
            spans[10 * i + 5..10 * i + 10].copy_from_slice(&(data.len() as u64).to_be_bytes()[3..]);
            for part in data.chunks(BLOCK) {
                blocks.extend(Self::entry(cas.len(), part.len()));
                cas.extend(part);
                cas.resize(cas.len().next_multiple_of(16), 0);
            }
            Self::seal(&mut metas[24 * i..24 * i + 24], &data);
        }
        let mut toc = self.toc[..self.spans].to_vec();
        toc[28..32].copy_from_slice(&((blocks.len() / 12) as u32).to_le_bytes());
        toc.extend(spans);
        toc.extend(&self.toc[self.spans + 10 * self.count..self.blocks]);
        toc.extend(blocks);
        toc.extend(&self.toc[self.blocks + 12 * self.nblocks..self.metas]);
        toc.extend(metas);
        Ok((toc, cas))
    }
}

/// Package ids listed in a .utoc file. Empty when it cannot be read.
pub fn packages(path: &Path) -> HashSet<[u8; 8]> {
    let Ok(b) = fs::read(path) else { return HashSet::new() };
    if b.len() < HEAD || &b[..16] != MAGIC {
        return HashSet::new();
    }
    let n = uint(&b[24..28]);
    b[HEAD..].chunks_exact(12).take(n).filter_map(|c| c[..8].try_into().ok()).collect()
}

/// Files below `folder`, in name order. Bounded, so choosing a whole drive does not hang.
pub fn walk(folder: &Path, depth: usize, keep: &dyn Fn(&Path) -> bool) -> Vec<PathBuf> {
    fn go(dir: &Path, depth: usize, left: &mut usize, keep: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
        let Ok(list) = fs::read_dir(dir) else { return };
        let mut list: Vec<_> = list.flatten().collect();
        list.sort_by_key(|e| e.file_name());
        for e in list {
            if *left == 0 {
                return;
            }
            *left -= 1;
            let path = e.path();
            // Links are not followed: they can loop.
            match e.file_type() {
                Ok(t) if t.is_dir() && depth > 0 => go(&path, depth - 1, left, keep, out),
                Ok(t) if t.is_file() && keep(&path) => out.push(path),
                _ => {}
            }
        }
    }
    let (mut out, mut left) = (Vec::new(), 50_000);
    go(folder, depth, &mut left, keep, &mut out);
    out
}

pub fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// Writes everything to temporary files, then swaps them in together. A failure restores the old files.
pub fn commit(files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let temp = |p: &Path| {
        let mut name = p.file_name().unwrap_or_default().to_os_string();
        name.push(".tmp");
        p.with_file_name(name)
    };
    let work = || -> std::io::Result<()> {
        let mut old = Vec::new();
        for (path, data) in files {
            old.push(if path.exists() { Some(fs::read(path)?) } else { None });
            fs::write(temp(path), data)?;
        }
        for (n, (path, _)) in files.iter().enumerate() {
            if let Err(e) = fs::rename(temp(path), path) {
                for ((path, _), old) in files[..n].iter().zip(&old) {
                    match old {
                        Some(data) => fs::write(path, data)?,
                        None => fs::remove_file(path)?,
                    }
                }
                return Err(e);
            }
        }
        Ok(())
    };
    let result = work().map_err(|e| write_failed(&e));
    for (path, _) in files {
        let _ = fs::remove_file(temp(path)); // only left over after a failure
    }
    result
}

/// Saves a .utoc/.ucas pair.
pub fn pair(base: &Path, toc: Vec<u8>, cas: Vec<u8>) -> [(PathBuf, Vec<u8>); 2] {
    [(base.with_extension("ucas"), cas), (base.with_extension("utoc"), toc)]
}

/// Keeps the untouched files once, before the first change.
pub fn keep(base: &Path, store: &Store) -> Result<()> {
    if base.with_extension("utoc").exists() {
        return Ok(());
    }
    if let Some(dir) = base.parent() {
        fs::create_dir_all(dir).map_err(|e| write_failed(&e))?;
    }
    commit(&pair(base, store.toc.clone(), store.cas.clone()))
}
