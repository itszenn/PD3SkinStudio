//! Pillow pictures that move.
//!
//! The material of "Animated phone Master" plays the pages of one large picture. It reads the second picture
//! coordinates of a model and shows `(uv / 2 + page) / (columns, rows)`, so those coordinates are made twice
//! as large and a page fills its place completely.
use crate::bc1;
use crate::error::{Error, Result, err, fail};
use crate::iostore::{f32_at, find, u32_at};
use crate::phone_new::{MASTER, screen, setting, short};
use crate::zen::{Open, Package, script, wide};

/// Frames, pages in a row, pages in a column and the width of a page. Every page is 1024 high.
/// No side is over 8192. 128 frames are less wide, so they still take only 29 MB.
const LAYOUTS: [(usize, usize, usize, usize); 6] =
    [(12, 4, 3, 672), (24, 6, 4, 672), (48, 8, 6, 672), (64, 8, 8, 672), (96, 12, 8, 672), (128, 16, 8, 448)];
pub const HEIGHT: usize = 1024;
/// The part of the 1024 wide pillow picture that is on a page. The model uses 660.
const SHOWN: usize = 672;
/// Front and back together, on the picture.
const SIDES: usize = 648;
/// How dull the surface is. The phone has 0, which is glass.
const DULL: f32 = 0.9;

fn odd() -> Error {
    err("The moving picture of this pillow mod could not be read.")
}

/// A moving picture: all pages in one BC1 texture.
#[derive(Clone)]
pub struct Film {
    layout: usize,
    speed: f32,
    data: Vec<u8>,
}

/// Loops a second.
pub fn check_speed(speed: f32) -> Result<f32> {
    if (0.05..=10.0).contains(&speed) { Ok(speed) } else { fail("The playback speed is out of range.") }
}

/// The second picture coordinates for the first ones.
pub fn coordinates(u: f32, v: f32) -> [f32; 2] {
    [u * 2.0 * 1024.0 / SHOWN as f32, v * 2.0]
}

impl Film {
    /// An empty one. Pages are put in one by one.
    pub fn new(frames: usize, speed: f32) -> Result<Film> {
        let layout = LAYOUTS.iter().position(|l| l.0 == frames).ok_or_else(|| err("This number of frames is not supported."))?;
        let (_, cols, rows, width) = LAYOUTS[layout];
        Ok(Film { layout, speed: check_speed(speed)?, data: vec![0; cols * width * rows * HEIGHT / 2] })
    }
    pub fn frames(&self) -> usize {
        LAYOUTS[self.layout].0
    }
    pub fn speed(&self) -> f32 {
        self.speed
    }
    pub fn with_speed(mut self, speed: f32) -> Result<Film> {
        self.speed = check_speed(speed)?;
        Ok(self)
    }
    /// Width of a page.
    pub fn width(&self) -> usize {
        LAYOUTS[self.layout].3
    }
    fn size(&self) -> [u32; 2] {
        let (_, cols, rows, width) = LAYOUTS[self.layout];
        [(cols * width) as u32, (rows * HEIGHT) as u32]
    }
    /// Bytes of a row of blocks on a page, and where row `y` of page `n` is.
    fn row(&self, n: usize, y: usize) -> std::ops::Range<usize> {
        let (_, cols, _, width) = LAYOUTS[self.layout];
        let one = width / 4 * 8;
        let at = ((n / cols * HEIGHT / 4 + y) * cols + n % cols) * one;
        at..at + one
    }
    /// `rgb` is a page as RGB8.
    pub fn set_page(&mut self, n: usize, rgb: &[u8]) -> Result<()> {
        let width = self.width();
        if n >= self.frames() || rgb.len() != width * HEIGHT * 3 {
            return Err(odd());
        }
        for (y, line) in bc1::encode_rgb8(rgb, width, HEIGHT).chunks_exact(width / 4 * 8).enumerate() {
            let to = self.row(n, y);
            self.data[to].copy_from_slice(line);
        }
        Ok(())
    }
    pub fn page(&self, n: usize) -> Result<Vec<u8>> {
        if n >= self.frames() {
            return Err(odd());
        }
        let blocks: Vec<u8> = (0..HEIGHT / 4).flat_map(|y| self.data[self.row(n, y)].iter().copied()).collect();
        Ok(bc1::decode(&blocks, self.width(), HEIGHT))
    }
    /// Tells one from another. The speed does not count.
    pub fn print(&self) -> String {
        blake3::hash(&self.data).to_hex()[..32].to_string()
    }

    /// Front and back exchanged: half a turn of both together. Blocks are moved, so nothing is lost.
    pub fn exchanged(&self) -> Film {
        let mut out = self.clone();
        let used = SIDES * self.width() / SHOWN / 4 * 8;
        for n in 0..self.frames() {
            for y in 0..HEIGHT / 4 {
                let from = &self.data[self.row(n, HEIGHT / 4 - 1 - y)][..used];
                let to = self.row(n, y).start;
                for (to, from) in out.data[to..to + used].chunks_exact_mut(8).zip(from.chunks_exact(8).rev()) {
                    let bits = from[4..].iter().fold(0u32, |v, b| v << 8 | b.reverse_bits() as u32);
                    // Reversed as pairs of bits: the bits of each pair keep their order.
                    let bits = (bits >> 1 & 0x5555_5555) | (bits & 0x5555_5555) << 1;
                    to[..4].copy_from_slice(&from[..4]);
                    to[4..].copy_from_slice(&bits.to_le_bytes());
                }
            }
        }
        out
    }

    /// The texture package. It keeps its picture data inside.
    pub fn texture(&self, path: &str) -> Vec<u8> {
        let wh = self.size().map(u32::to_le_bytes).concat();
        let mut d = vec![4, 4, 0x16, 3];
        d.extend(&wh);
        d.extend(&blake3::hash(&self.data).as_bytes()[..16]);
        d.extend([1, 0, 0, 0, 0, 5, 0, 5, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        d.extend((self.data.len() as u64 + 76).to_le_bytes());
        d.extend([0; 16]);
        d.extend(&wh);
        d.extend([1, 0, 0, 0, 8, 0, 0, 0]);
        d.extend(b"PF_DXT1\0");
        d.extend([0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        let at = d.len() as u64;
        d.extend(&self.data);
        d.extend(&wh);
        d.extend([1, 0, 0, 0]);
        d.extend([0; 12]);
        Package {
            names: &["None", "PF_DXT1", short(path), path],
            imports: &[
                script("/Script/Engine/Texture2D"),
                script("/Script/Engine"),
                script("/Script/Engine/Default__Texture2D"),
            ],
            class: 0,
            template: 2,
            flags: 3,
            needs: &[],
            packages: &[],
            objects: &[],
            bulk: Some((at, self.data.len() as u64)),
            cooked: 0x329,
        }
        .write(&d)
    }

    /// The material package: the settings of the phone screen with other numbers.
    pub fn material(&self, path: &str, texture: &str) -> Result<Vec<u8>> {
        let (frames, cols, rows, _) = LAYOUTS[self.layout];
        let mut m = Open::read(&screen(0, 1)).ok_or_else(odd)?;
        let atlas = m.packages.iter().find(|p| *p != MASTER).map(|p| wide(short(p))).ok_or_else(odd)?;
        m.rename(path);
        m.packages = vec![texture.to_string(), MASTER.to_string()];
        *m.objects.iter_mut().find(|o| **o == atlas).ok_or_else(odd)? = wide(short(texture));
        for (name, value) in [(1, cols as f32), (2, frames as f32), (4, self.speed), (6, rows as f32)] {
            let at = find(&m.data, &[&[0, 7][..], &setting(name)[2..]].concat(), 0).ok_or_else(odd)? + 15;
            m.data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        // 0 is stored without a value.
        let zero = [&[0x80, 7, 2][..], &setting(5)].concat();
        let at = find(&m.data, &zero, 0).ok_or_else(odd)?;
        m.cut(at, zero.len());
        m.insert(at, &[&[0, 7][..], &setting(5), &DULL.to_le_bytes()].concat());
        Ok(m.write())
    }

    /// Whether a material plays a film.
    pub fn plays(material: &Open) -> bool {
        material.packages.iter().any(|p| p == MASTER)
    }
    pub fn read(material: &Open, texture: &[u8]) -> Result<Film> {
        let value = |name| find(&material.data, &setting(name), 0).and_then(|p| f32_at(&material.data, p + 15)).ok_or_else(odd);
        let film = Film::new(value(2)? as usize, value(4)?)?;
        let (_, cols, rows, _) = LAYOUTS[film.layout];
        let at = find(texture, b"\x08\0\0\0PF_DXT1\0", 0).ok_or_else(odd)? + 4;
        let size = [u32_at(texture, at - 16), u32_at(texture, at - 12)];
        let data = texture.get(at + 20..at + 20 + film.data.len()).ok_or_else(odd)?;
        if size != film.size().map(Some) || value(1)? as usize != cols || value(6)? as usize != rows {
            return Err(odd());
        }
        Ok(Film { data: data.to_vec(), ..film })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(film: &Film, n: usize) -> Vec<u8> {
        let w = film.width();
        (0..HEIGHT).flat_map(|y| (0..w).flat_map(move |x| [(x / 8 * 8 * 255 / w) as u8, (y / 8 * 2 % 256) as u8, (n * 20) as u8])).collect()
    }

    #[test]
    fn pages_survive_writing_and_turning() {
        for frames in [12, 128] {
            let mut film = Film::new(frames, 0.4).unwrap();
            for n in [0, 5, frames - 1] {
                film.set_page(n, &page(&film, n)).unwrap();
            }
            let material = film.material("/Game/A/M_One", "/Game/A/T_One").unwrap();
            let material = Open::read(&material).unwrap();
            assert!(Film::plays(&material));
            let again = Film::read(&material, &film.texture("/Game/A/T_One")).unwrap();
            assert!(again.data == film.data && again.speed == 0.4 && again.frames() == frames);

            let (w, used) = (film.width(), SIDES * film.width() / SHOWN);
            let (before, turned) = (film.page(5).unwrap(), film.exchanged().page(5).unwrap());
            for (x, y) in [(0, 0), (3, 1), (used - 1, 1000), (used / 2, 517), (used, 9), (w - 1, 1023)] {
                let (fx, fy) = if x < used { (used - 1 - x, HEIGHT - 1 - y) } else { (x, y) };
                assert_eq!(turned[(y * w + x) * 3..][..3], before[(fy * w + fx) * 3..][..3], "{x} {y}");
            }
            assert!(film.exchanged().exchanged().data == film.data);
        }
    }
}
