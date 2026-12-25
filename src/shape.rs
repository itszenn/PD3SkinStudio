//! Reshapes the pillow. Points are (width, length, thickness towards the front), centred on zero.
use rayon::prelude::*;
use std::collections::HashMap;

pub type V3 = [f64; 3];
/// Where the front, back and seam pieces end along U.
const FRONT_U: f64 = 0.316;
const SIDE_U: f64 = 0.6323;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape {
    pub width: f64,
    pub thickness: f64,
    /// 0 keeps the wrinkles, 1 is completely smooth.
    pub flat: f64,
}

impl Default for Shape {
    fn default() -> Self {
        Shape { width: 1.0, thickness: 1.0, flat: 0.0 }
    }
}

impl Shape {
    /// What a new pillow and a reset pillow look like: wider, thinner and smoother than the
    /// original, so the picture shows better. Same as the button in web/pillow.js.
    pub const START: Shape = Shape { width: 1.3, thickness: 0.7, flat: 0.5 };

    pub fn valid(&self) -> bool {
        (0.8..=1.6).contains(&self.width) && (0.4..=1.2).contains(&self.thickness) && (0.0..=1.0).contains(&self.flat)
    }
}

fn zip(a: V3, b: V3, f: impl Fn(f64, f64) -> f64) -> V3 {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}
fn add(a: V3, b: V3) -> V3 {
    zip(a, b, |x, y| x + y)
}
fn sub(a: V3, b: V3) -> V3 {
    zip(a, b, |x, y| x - y)
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn unit(v: V3, least: f64) -> V3 {
    let n = dot(v, v).sqrt().max(least);
    v.map(|x| x / n)
}

pub fn bounds(p: &[V3]) -> (V3, V3) {
    p.iter().fold(([f64::MAX; 3], [f64::MIN; 3]), |(lo, hi), v| (zip(lo, *v, f64::min), zip(hi, *v, f64::max)))
}

/// Moves points so the picture spreads evenly over the surface; only the rim stays round.
fn flatten(pos: &[V3], uv: &[[f64; 2]], weld: &[usize], welds: usize, amount: f64) -> Vec<V3> {
    let (lo, hi) = bounds(pos);
    let half = sub(hi, lo).map(|v| v / 2.0);
    let radius = 0.45 * half[0];
    let edge = |t: f64, h: f64| {
        let d = ((1.0 - t.abs()) * h / radius).min(1.0);
        (1.0 - (1.0 - d) * (1.0 - d)).sqrt()
    };
    let mut moves: Vec<V3> = pos
        .iter()
        .zip(uv)
        .map(|(p, [u, v])| {
            let front = *u < FRONT_U;
            let a = ((if front { *u } else { u - FRONT_U }) / FRONT_U * 2.0 - 1.0).clamp(-1.0, 1.0);
            let b = (if front { 1.0 - 2.0 * v } else { 2.0 * v - 1.0 }).clamp(-1.0, 1.0);
            let depth = edge(a, half[0]) * edge(b, half[1]) * half[2];
            sub([a * half[0], b * half[1], if front { depth } else { -depth }], *p)
        })
        .collect();

    // The seam has its own picture coordinates, so it follows the nearest face points.
    let on_face = |i: &usize| uv[*i][0] < SIDE_U && moves[*i][0].abs() < 0.28 * half[0] && moves[*i][1].abs() < 0.16 * half[1];
    let (face, seam): (Vec<usize>, Vec<usize>) = (0..pos.len()).partition(on_face);
    if face.len() > 8 {
        let soft = (0.01 * half[0]).powi(2);
        let followed: Vec<V3> = seam
            .par_iter()
            .map(|s| {
                let mut near: Vec<(f64, usize)> = face
                    .iter()
                    .map(|f| {
                        let d = sub(pos[*s], pos[*f]);
                        (dot(d, d), *f)
                    })
                    .collect();
                // Points at the same place are equally near; the order of the points decides, so results repeat.
                near.select_nth_unstable_by(8, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let (mut sum, mut total) = ([0.0; 3], 0.0);
                for (d, f) in &near[..8] {
                    let w = 1.0 / (d + soft);
                    sum = zip(sum, moves[*f], |s, m| s + m * w);
                    total += w;
                }
                sum.map(|v| v / total)
            })
            .collect();
        for (s, m) in seam.iter().zip(followed) {
            moves[*s] = m;
        }
    }

    // Points that share a place must move together, or gaps open.
    let mut mean = vec![([0.0; 3], 0.0); welds];
    for (w, m) in weld.iter().zip(&moves) {
        mean[*w] = (add(mean[*w].0, *m), mean[*w].1 + 1.0);
    }
    pos.iter().zip(weld).map(|(p, w)| zip(*p, mean[*w].0, |p, m| p + m / mean[*w].1 * amount)).collect()
}

fn normals(pos: &[V3], weld: &[usize], welds: usize, tris: &[[usize; 3]]) -> Vec<V3> {
    let mut out = vec![[0.0; 3]; welds];
    for t in tris {
        let n = cross(sub(pos[t[1]], pos[t[0]]), sub(pos[t[2]], pos[t[0]]));
        for i in t {
            out[weld[*i]] = add(out[weld[*i]], n);
        }
    }
    weld.iter().map(|w| unit(out[*w], 1e-12)).collect()
}

/// Applies the rotation that takes `a` to `b`.
fn rotate(v: V3, a: V3, b: V3) -> V3 {
    let c = cross(a, b);
    let d = dot(a, b).max(-0.999);
    let once = cross(c, v);
    add(add(v, once), cross(c, once).map(|x| x / (1.0 + d)))
}

/// The reshaped points, and the given normals and tangents turned to fit the new surface.
pub fn deform(pos: &[V3], vectors: Vec<Vec<V3>>, uv: &[[f64; 2]], tris: &[[usize; 3]], shape: Shape) -> (Vec<V3>, Vec<Vec<V3>>) {
    if shape == Shape::default() {
        return (pos.to_vec(), vectors);
    }
    let (lo, hi) = bounds(pos);
    let size = sub(hi, lo).into_iter().fold(0.0, f64::max);
    let mut seen = HashMap::new();
    let weld: Vec<usize> = pos
        .iter()
        .map(|p| {
            let next = seen.len();
            *seen.entry(p.map(|v| (v / size * 1e5).round_ties_even() as i64)).or_insert(next)
        })
        .collect();
    let mut new = if shape.flat > 0.0 { flatten(pos, uv, &weld, seen.len(), shape.flat) } else { pos.to_vec() };
    for p in &mut new {
        p[0] *= shape.width;
        p[2] *= shape.thickness;
    }
    let (a, b) = (normals(pos, &weld, seen.len(), tris), normals(&new, &weld, seen.len(), tris));
    let turned = vectors.into_iter().map(|vs| vs.into_iter().enumerate().map(|(i, v)| rotate(v, a[i], b[i])).collect()).collect();
    (new, turned)
}
