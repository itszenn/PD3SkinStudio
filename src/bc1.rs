//! BC1 (DXT1) and BC4-style alpha blocks, plus the mip chain of the pillow texture.
use rayon::prelude::*;

type Rgb = [f32; 3];
type Block = [Rgb; 16];

/// Share of the first end colour for each palette index (four-colour mode).
const WEIGHT: [f32; 4] = [1.0, 0.0, 2.0 / 3.0, 1.0 / 3.0];

fn mix(a: Rgb, b: Rgb, f: impl Fn(f32, f32) -> f32) -> Rgb {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

fn dot(a: Rgb, b: Rgb) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn to565(c: Rgb) -> u16 {
    let q = |v: f32, m: f32| (v.clamp(0.0, 255.0) * m / 255.0).round_ties_even() as u16;
    q(c[0], 31.0) << 11 | q(c[1], 63.0) << 5 | q(c[2], 31.0)
}

fn from565(v: u16) -> Rgb {
    let (r, g, b) = (v >> 11, v >> 5 & 63, v & 31);
    [(r << 3 | r >> 2) as f32, (g << 2 | g >> 4) as f32, (b << 3 | b >> 2) as f32]
}

struct Fit {
    a: u16,
    b: u16,
    index: [u8; 16],
    error: f32,
}

/// Quantises both ends and picks the nearest entry per pixel. Always opaque: `a > b`.
fn fit(px: &Block, e0: Rgb, e1: Rgb) -> Fit {
    let (x, y) = (to565(e0), to565(e1));
    let (mut a, mut b) = (x.max(y), x.min(y));
    if a == b {
        if b > 0 { b -= 1 } else { a = 1 }
    }
    let (c0, c1) = (from565(a), from565(b));
    let palette = WEIGHT.map(|w| mix(c0, c1, |x, y| x * w + y * (1.0 - w)));
    let (mut index, mut error) = ([0; 16], 0.0);
    for (i, p) in index.iter_mut().zip(px) {
        let mut best = f32::MAX;
        for (k, c) in palette.iter().enumerate() {
            let d = mix(*p, *c, |x, y| x - y);
            let e = dot(d, d);
            if e < best {
                best = e;
                *i = k as u8;
            }
        }
        error += best;
    }
    Fit { a, b, index, error }
}

fn encode_block(px: &Block) -> [u8; 8] {
    let mean = px.iter().fold([0.0; 3], |m, p| mix(m, *p, |a, b| a + b / 16.0));
    let mut cov = [[0.0f32; 3]; 3];
    for p in px {
        let d = mix(*p, mean, |a, b| a - b);
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += d[i] * d[j];
            }
        }
    }
    // Main colour direction by power iteration, starting from the strongest channel.
    let top = (0..3).max_by(|i, j| cov[*i][*i].total_cmp(&cov[*j][*j])).unwrap_or(1);
    let mut axis = cov[top];
    for _ in 0..12 {
        let v = [dot(cov[0], axis), dot(cov[1], axis), dot(cov[2], axis)];
        let n = dot(v, v).sqrt();
        axis = if n > 1e-12 { v.map(|x| x / n) } else { [0.0; 3] };
    }
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in px {
        let t = dot(mix(*p, mean, |a, b| a - b), axis);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    let mut best = fit(px, mix(mean, axis, |m, a| m + a * hi), mix(mean, axis, |m, a| m + a * lo));

    for _ in 0..3 {
        // Least squares: the best end colours for the current indexes.
        let (mut aa, mut bb, mut ab, mut ax, mut bx) = (0.0, 0.0, 0.0, [0.0; 3], [0.0; 3]);
        for (p, i) in px.iter().zip(best.index) {
            let w = WEIGHT[i as usize];
            aa += w * w;
            bb += (1.0 - w) * (1.0 - w);
            ab += w * (1.0 - w);
            ax = mix(ax, *p, |s, v| s + v * w);
            bx = mix(bx, *p, |s, v| s + v * (1.0 - w));
        }
        let det = aa * bb - ab * ab;
        if det <= 1e-3 {
            break;
        }
        let next = fit(px, mix(ax, bx, |a, b| (a * bb - b * ab) / det), mix(ax, bx, |a, b| (b * aa - a * ab) / det));
        if next.error >= best.error {
            break;
        }
        best = next;
    }
    let bits = best.index.iter().rev().fold(0u32, |v, i| v << 2 | *i as u32);
    let mut out = [0; 8];
    out[..2].copy_from_slice(&best.a.to_le_bytes());
    out[2..4].copy_from_slice(&best.b.to_le_bytes());
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

/// Encodes a row-major image. Edges are repeated when a side is not a multiple of four.
pub fn encode(px: &[Rgb], w: usize, h: usize) -> Vec<u8> {
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    (0..bw * bh)
        .into_par_iter()
        .with_min_len(64)
        .flat_map_iter(|n| {
            let (x, y) = (n % bw * 4, n / bw * 4);
            encode_block(&std::array::from_fn(|k| px[(y + k / 4).min(h - 1) * w + (x + k % 4).min(w - 1)]))
        })
        .collect()
}

pub fn encode_rgb8(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let px: Vec<Rgb> = px.chunks_exact(3).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    encode(&px, w, h)
}

/// Decodes to RGB8.
pub fn decode(data: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0; w * h * 3];
    for (n, b) in data.chunks_exact(8).take(w / 4 * (h / 4)).enumerate() {
        let (a, c) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
        let wide =
            |v: u16| [(v >> 11) as f32 * 255.0 / 31.0, (v >> 5 & 63) as f32 * 255.0 / 63.0, (v & 31) as f32 * 255.0 / 31.0];
        let (p, q) = (wide(a), wide(c));
        let palette = if a > c {
            [p, q, mix(p, q, |x, y| (2.0 * x + y) / 3.0), mix(p, q, |x, y| (x + 2.0 * y) / 3.0)]
        } else {
            [p, q, mix(p, q, |x, y| (x + y) / 2.0), [0.0; 3]]
        }
        .map(|c| c.map(|v| (v + 0.5) as u8));
        let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        for k in 0..16 {
            let at = ((n / (w / 4) * 4 + k / 4) * w + n % (w / 4) * 4 + k % 4) * 3;
            out[at..at + 3].copy_from_slice(&palette[(bits >> (2 * k) & 3) as usize]);
        }
    }
    out
}

/// The eight alpha bytes of each DXT5 block.
pub fn encode_alpha(a: &[u8], w: usize, h: usize) -> Vec<[u8; 8]> {
    (0..w / 4 * (h / 4))
        .map(|n| {
            let px: [i32; 16] = std::array::from_fn(|k| a[(n / (w / 4) * 4 + k / 4) * w + n % (w / 4) * 4 + k % 4] as i32);
            let (hi, lo) = px.iter().fold((0, 255), |(h, l), v| (h.max(*v), l.min(*v)));
            let mut bits = 0u64;
            for (k, v) in px.iter().enumerate() {
                let level = (((hi - v) * 7) as f64 / (hi - lo).max(1) as f64).round_ties_even() as u64;
                let index = match level {
                    0 => 0,
                    7 => 1,
                    v => v + 1,
                };
                bits |= index << (3 * k);
            }
            let mut out = [0; 8];
            out[0] = hi as u8;
            out[1] = lo as u8;
            out[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
            out
        })
        .collect()
}

/// Halves the square image in linear light and encodes every listed size.
pub fn mip_chain(rgb: &[u8], size: usize, sizes: &[usize]) -> Vec<Vec<u8>> {
    let mut side = size;
    let mut lin: Vec<Rgb> = rgb
        .chunks_exact(3)
        .map(|p| {
            [p[0], p[1], p[2]].map(|v| {
                let s = v as f32 / 255.0;
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            })
        })
        .collect();
    let mut out = Vec::new();
    for &target in sizes {
        while side > target {
            let old = side;
            side /= 2;
            lin = (0..side * side)
                .map(|n| {
                    let at = n / side * 2 * old + n % side * 2;
                    std::array::from_fn(|c| (lin[at][c] + lin[at + old][c] + lin[at + 1][c] + lin[at + old + 1][c]) / 4.0)
                })
                .collect();
        }
        let srgb: Vec<Rgb> = lin
            .iter()
            .map(|p| p.map(|v| if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } * 255.0))
            .collect();
        out.push(encode(&srgb, side, side));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_colours_survive() {
        for c in [[0u8, 0, 0], [255, 255, 255], [232, 227, 218], [1, 0, 0]] {
            let px: Vec<u8> = c.repeat(64);
            let back = decode(&encode_rgb8(&px, 8, 8), 8, 8);
            assert!(back.chunks(3).all(|p| p.iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 5)), "{c:?} {:?}", &back[..3]);
        }
    }

    #[test]
    fn small_mips_are_one_block() {
        let mips = mip_chain(&[128; 16 * 16 * 3], 16, &[16, 8, 4, 2, 1]);
        assert_eq!(mips.iter().map(Vec::len).collect::<Vec<_>>(), [128, 32, 8, 8, 8]);
    }

    #[test]
    fn alpha_ends_and_middle() {
        let mut a = [0u8; 16];
        a[0] = 140;
        a[1] = 70;
        let b = encode_alpha(&a, 4, 4)[0];
        assert_eq!((b[0], b[1]), (140, 0));
        assert_eq!(b[2] & 7, 0); // highest
        assert!(matches!(b[2] >> 3 & 7, 4 | 5)); // halfway
    }
}
