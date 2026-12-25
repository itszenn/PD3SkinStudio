//! Decoder for the Kraken-compressed blocks found in packaged mods.
//! Any malformed input gives `None`; nothing here trusts the data.

struct Bits<'a> {
    b: &'a [u8],
    pos: usize,
    back: bool,
}

impl<'a> Bits<'a> {
    fn forward(b: &'a [u8], at: usize) -> Self {
        Bits { b, pos: at * 8, back: false }
    }
    /// Reads whole bytes from the end towards the start.
    fn backward(b: &'a [u8]) -> Self {
        Bits { b, pos: 0, back: true }
    }
    fn bit(&mut self) -> u64 {
        let i = self.pos >> 3;
        let byte = if self.back { self.b.len().checked_sub(i + 1).map(|k| self.b[k]) } else { self.b.get(i).copied() };
        let v = byte.unwrap_or(0) >> (7 - (self.pos & 7)) & 1;
        self.pos += 1;
        v as u64
    }
    fn bits(&mut self, n: u32) -> u64 {
        (0..n).fold(0, |v, _| v << 1 | self.bit())
    }
    fn zeros(&mut self) -> Option<u32> {
        let mut n = 0;
        while self.bit() == 0 {
            n += 1;
            if n > 40 {
                return None;
            }
        }
        Some(n)
    }
    /// A one followed by `n` read bits.
    fn lead(&mut self, n: u32) -> i64 {
        (1 << n | self.bits(n)) as i64
    }
    fn gamma(&mut self) -> Option<i64> {
        let n = self.zeros()? + 1;
        Some(self.lead(n) - 1)
    }
}

fn unzigzag(v: i64) -> i64 {
    -(v & 1) ^ (v >> 1)
}

type Codes = Vec<(u32, u8)>;

fn length(v: i64) -> Option<u32> {
    (1..=11).contains(&v).then_some(v as u32)
}

fn huffman_old(r: &mut Bits) -> Option<Codes> {
    let mut out = Vec::new();
    if r.bit() == 1 {
        let (mut sym, mut avg) = (0i64, 32i64);
        let fb = r.bits(2) as u32;
        let mut skip = r.bit() == 1;
        loop {
            if !skip {
                sym += r.gamma()?;
                if sym >= 256 {
                    break;
                }
            }
            skip = false;
            for _ in 0..r.gamma()? {
                let z = r.zeros()? as i64;
                let v = r.lead(fb) + ((z - 1) << fb);
                let len = length(unzigzag(v) + ((avg + 2) >> 2))?;
                avg = len as i64 + ((3 * avg + 2) >> 2);
                out.push((len, u8::try_from(sym).ok()?));
                sym += 1;
            }
            if sym == 256 {
                break;
            }
        }
    } else {
        match r.bits(8) {
            0 => return None,
            1 => out.push((0, r.bits(8) as u8)),
            n => {
                let width = r.bits(3) as u32;
                for _ in 0..n {
                    let sym = r.bits(8) as u8;
                    out.push((length(r.bits(width) as i64 + 1)?, sym));
                }
            }
        }
    }
    Some(out)
}

fn huffman_new(r: &mut Bits) -> Option<Codes> {
    let fb = r.bits(2) as u32;
    let n = r.bits(8) as usize + 1;
    let ranges = if n == 256 {
        0
    } else {
        let x = 2 * (257 - n).min(n) as u64;
        let nb = u64::BITS - (x - 1).leading_zeros();
        let save = r.pos;
        let v = r.bits(nb);
        let z = (1 << nb) - x;
        if v >> 1 >= z {
            v - z
        } else {
            r.pos = save + nb as usize - 1;
            v >> 1
        }
    } as usize;
    let mut c = (0..n + ranges).map(|_| r.zeros().map(i64::from)).collect::<Option<Vec<_>>>()?;
    for v in &mut c[..n] {
        *v = *v << fb | r.bits(fb) as i64;
    }
    let mut running = 0x1e;
    let mut lens = Vec::with_capacity(n);
    for v in &c[..n] {
        let v = unzigzag(*v);
        lens.push(length(v + (running >> 2) + 1)?);
        running += v;
    }
    let spans = &c[n..];
    let (mut syms, mut k, mut s) = (Vec::with_capacity(n), 0, 0i64);
    if ranges & 1 == 1 {
        s = r.lead(spans[0] as u32 + 1) - 1;
        k = 1;
    }
    for _ in 0..ranges >> 1 {
        let num = r.lead(spans[k] as u32);
        let gap = r.lead(spans[k + 1] as u32 + 1) - 1;
        k += 2;
        if s + num > 256 {
            return None;
        }
        syms.extend(s..s + num);
        s += num + gap;
    }
    let rest = n.checked_sub(syms.len())? as i64;
    if s + rest > 256 {
        return None;
    }
    syms.extend(s..s + rest);
    Some(lens.into_iter().zip(syms.into_iter().map(|v| v as u8)).collect())
}

fn table(mut codes: Codes) -> Option<Vec<(u32, u8)>> {
    codes.sort_by_key(|c| c.0);
    let (mut t, mut code) = (vec![(0, 0); 2048], 0usize);
    for (len, sym) in codes {
        for x in 0..1usize << (11 - len) {
            let i = (code + x) as u32;
            *t.get_mut((i.reverse_bits() >> 21) as usize)? = (len, sym);
        }
        code += 1 << (11 - len);
        if code > 2048 {
            return None;
        }
    }
    (code == 2048).then_some(t)
}

/// Three interleaved streams: from the start, backwards from the end, and forwards from `mid`.
fn streams(b: &[u8], a: usize, mid: usize, end: usize, n: usize, t: &[(u32, u8)]) -> Option<Vec<u8>> {
    let (left, right) = (b.get(a..mid)?, b.get(mid..end)?);
    let mut out = vec![0; n];
    for j in 0..3 {
        let d = if j == 0 { left } else { right };
        let (mut p, mut acc, mut nb) = (0usize, 0u32, 0u32);
        for i in (j..n).step_by(3) {
            while nb < 11 {
                let k = if j == 1 { d.len().wrapping_sub(p + 1) } else { p };
                acc |= (d.get(k).copied().unwrap_or(0) as u32) << nb;
                p += 1;
                nb += 8;
            }
            let (len, sym) = t[(acc & 2047) as usize];
            acc >>= len;
            nb -= len;
            out[i] = sym;
        }
    }
    Some(out)
}

fn be(b: &[u8], at: usize, n: usize) -> Option<usize> {
    Some(b.get(at..at + n)?.iter().fold(0, |v, x| v << 8 | *x as usize))
}

fn le16(b: &[u8], at: usize) -> Option<usize> {
    Some(*b.get(at)? as usize | (*b.get(at + 1)? as usize) << 8)
}

/// One entropy-coded byte array: the bytes and the position after it.
fn array(b: &[u8], mut p: usize, depth: u32) -> Option<(Vec<u8>, usize)> {
    let c = *b.get(p)? as usize;
    let kind = c >> 4 & 7;
    if depth > 8 {
        return None;
    }
    if kind == 0 {
        let n;
        if c & 0x80 != 0 {
            n = be(b, p, 2)? & 0xfff;
            p += 2;
        } else {
            n = be(b, p, 3)?;
            p += 3;
        }
        return Some((b.get(p..p + n)?.to_vec(), p + n));
    }
    let (size, n);
    if c & 0x80 != 0 {
        let v = be(b, p, 3)?;
        size = v & 0x3ff;
        n = size + (v >> 10 & 0x3ff) + 1;
        p += 3;
    } else {
        let v = be(b, p + 1, 4)?;
        size = v & 0x3ffff;
        n = ((v >> 18 | c << 14) & 0x3ffff) + 1;
        p += 5;
    }
    let e = p + size;
    if e > b.len() {
        return None;
    }
    let out = match kind {
        2 | 4 => {
            let mut r = Bits::forward(b, p);
            let codes = if r.bit() == 0 {
                huffman_old(&mut r)?
            } else if r.bit() == 0 {
                huffman_new(&mut r)?
            } else {
                return None;
            };
            let mut q = r.pos.div_ceil(8);
            if let [(_, sym)] = codes[..] {
                return Some((vec![sym; n], e));
            }
            let t = table(codes)?;
            if kind == 2 {
                let m = le16(b, q)?;
                q += 2;
                streams(b, q, q + m, e, n, &t)?
            } else {
                let half = n.div_ceil(2);
                let m = le16(b, q)? | (*b.get(q + 2)? as usize) << 16;
                q += 3;
                let mid = q + m;
                let first = le16(b, q)?;
                q += 2;
                let second = le16(b, mid)?;
                let mut out = streams(b, q, q + first, mid, half, &t)?;
                out.extend(streams(b, mid + 2, mid + 2 + second, e, n - half, &t)?);
                out
            }
        }
        3 if size == 1 => vec![*b.get(p)?; n],
        3 => {
            let d = if *b.get(p)? != 0 {
                let (mut x, q) = array(b, p, depth + 1)?;
                x.extend(b.get(q..e)?);
                x
            } else {
                b.get(p + 1..e)?.to_vec()
            };
            let (mut a, mut z, mut fill, mut out) = (0, d.len(), 0, Vec::with_capacity(n));
            while a < z {
                let c = d[z - 1] as usize;
                let (mut copy, mut run) = (0, 0);
                if c == 0 || c >= 0x30 {
                    z -= 1;
                    copy = !c & 15;
                    run = c >> 4;
                } else if c == 1 {
                    fill = d[a];
                    a += 1;
                    z -= 1;
                } else {
                    let w = *d.get(z.checked_sub(2)?)? as usize | c << 8;
                    z -= 2;
                    if c >= 0x10 {
                        let w = w - 4096;
                        copy = w & 63;
                        run = w >> 6;
                    } else if c >= 9 {
                        run = (w - 0x8ff) * 128;
                    } else {
                        copy = (w - 511) * 64;
                    }
                }
                out.extend(d.get(a..a + copy)?);
                a += copy;
                if out.len() + run > n {
                    return None;
                }
                out.resize(out.len() + run, fill);
            }
            out
        }
        5 if *b.get(p)? & 0x80 == 0 => {
            let parts = b[p] & 0x7f;
            p += 1;
            let mut out = Vec::with_capacity(n);
            for _ in 0..parts {
                let (x, q) = array(b, p, depth + 1)?;
                out.extend(x);
                p = q;
            }
            out
        }
        _ => return None,
    };
    (out.len() == n).then_some((out, e))
}

/// One quantum of up to 128 KB: literals, commands, offsets and lengths, then the LZ copy.
fn quantum(b: &[u8], mut p: usize, mode: usize, out: &mut Vec<u8>, n: usize) -> Option<()> {
    let end = out.len() + n;
    if out.is_empty() {
        out.extend(b.get(p..p + 8)?);
        p += 8;
    }
    if *b.get(p)? & 0x80 != 0 {
        return None;
    }
    let next = |p: &mut usize| {
        let (v, q) = array(b, *p, 0)?;
        *p = q;
        Some(v)
    };
    let literals = next(&mut p)?;
    let commands = next(&mut p)?;
    let (mut scale, mut extra) = (0, Vec::new());
    if *b.get(p)? & 0x80 != 0 {
        scale = b[p] as i64 - 127;
        p += 1;
    }
    let packed = next(&mut p)?;
    if scale > 1 {
        extra = next(&mut p)?;
    }
    let packed_lengths = next(&mut p)?;

    let mut ends = [Bits::forward(b, p), Bits::backward(b)];
    let z = ends[1].zeros()?;
    let long = ends[1].lead(z) - 1;
    let mut offsets = Vec::with_capacity(packed.len());
    for (i, c) in packed.iter().map(|c| *c as i64).enumerate() {
        let r = &mut ends[i & 1];
        offsets.push(match scale {
            0 if c < 0xf0 => (r.lead((c >> 4) as u32 + 4) << 4) + (c & 15) - 248,
            0 => 8322816 + (r.lead((c - 0xf0) as u32 + 4) << 12) + r.bits(12) as i64,
            _ => {
                let k = (c >> 3) as u32;
                let o = ((8 + (c & 7)) << k | r.bits(k) as i64) - 8;
                if scale == 1 { o } else { scale * o + *extra.get(i)? as i64 }
            }
        });
    }
    if long > b.len() as i64 * 8 {
        return None;
    }
    let mut longs = Vec::new();
    for i in 0..long as usize {
        let r = &mut ends[i & 1];
        let z = r.zeros()?;
        longs.push(r.lead(z + 6) - 64);
    }
    let mut longs = longs.into_iter();
    let lengths = packed_lengths
        .iter()
        .map(|v| Some(if *v < 255 { *v as i64 } else { longs.next()? + 255 } + 3))
        .collect::<Option<Vec<_>>>()?;
    let (mut lengths, mut offsets) = (lengths.into_iter(), offsets.into_iter());

    let mut recent = [8i64; 3];
    let mut lit = literals.iter();
    let mut put = |out: &mut Vec<u8>, k: usize, last: i64| -> Option<()> {
        if out.len() + k > end {
            return None;
        }
        for _ in 0..k {
            let base = if mode == 1 { 0 } else { *out.get(out.len().checked_sub(last as usize)?)? };
            out.push(lit.next()?.wrapping_add(base));
        }
        Some(())
    };
    for f in commands {
        let k = (f & 3) as usize;
        put(out, if k == 3 { lengths.next()? as usize } else { k }, recent[0])?;
        let slot = (f >> 6) as usize;
        let o = if slot == 3 { offsets.next()? } else { recent[slot] };
        recent.copy_within(0..slot.min(2), 1);
        recent[0] = o;
        let m = (f >> 2 & 15) as usize;
        let m = if m == 15 { 14 + lengths.next()? as usize } else { m + 2 };
        if o <= 0 || o as usize > out.len() || out.len() + m > end {
            return None;
        }
        for _ in 0..m {
            out.push(out[out.len() - o as usize]);
        }
    }
    let rest = end - out.len();
    put(out, rest, recent[0])?;
    lit.next().is_none().then_some(())
}

pub fn decompress(b: &[u8], size: usize) -> Option<Vec<u8>> {
    if b.first()? & 15 != 12 || *b.get(1)? != 6 {
        return None;
    }
    if b[0] & 0x40 != 0 {
        return Some(b.get(2..2 + size)?.to_vec());
    }
    let (mut out, mut p) = (Vec::with_capacity(size), 2);
    while out.len() < size {
        let mut n = (size - out.len()).min(0x40000);
        let packed = be(b, p, 3)? & 0x3ffff;
        p += 3;
        if packed == 0x3ffff {
            out.resize(out.len() + n, *b.get(p)?);
            p += 1;
            continue;
        }
        let end = p + packed + 1;
        if packed + 1 == n {
            out.extend(b.get(p..end)?);
            p = end;
            continue;
        }
        while n > 0 {
            let d = n.min(0x20000);
            let head = be(b, p, 3)?;
            if head & 0x800000 != 0 {
                p += 3;
                let s = head & 0x7ffff;
                if s < d {
                    quantum(b.get(..p + s)?, p, head >> 19 & 15, &mut out, d)?;
                } else {
                    out.extend(b.get(p..p + d)?);
                }
                p += s;
            } else {
                let (x, q) = array(b, p, 0)?;
                out.extend(x);
                p = q;
            }
            n -= d;
        }
        p = end;
    }
    (out.len() == size).then_some(out)
}
