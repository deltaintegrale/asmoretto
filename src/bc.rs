// SPDX-License-Identifier: GPL-3.0-only
//! Decodes block-compressed textures (BC1 to BC7) to RGBA.
fn c565(v: u16) -> [u8; 3] {
    let (r, g, b) = ((v >> 11) as u32, (v >> 5 & 63) as u32, (v & 31) as u32);
    [((r * 527 + 23) >> 6) as u8, ((g * 259 + 33) >> 6) as u8, ((b * 527 + 23) >> 6) as u8]
}
fn color(b: &[u8], out: &mut [[u8; 4]; 16], four: bool) {
    let (a, c) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
    let (p, q) = (c565(a), c565(c));
    let mix = |x: u32, y: u32, d: u32| -> [u8; 3] { std::array::from_fn(|i| ((p[i] as u32 * x + q[i] as u32 * y) / d) as u8) };
    let pal: [[u8; 4]; 4] = {
        let f = |c: [u8; 3], a: u8| [c[0], c[1], c[2], a];
        if a > c || four { [f(p, 255), f(q, 255), f(mix(2, 1, 3), 255), f(mix(1, 2, 3), 255)] } else { [f(p, 255), f(q, 255), f(mix(1, 1, 2), 255), [0, 0, 0, 0]] }
    };
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    for i in 0..16 { out[i] = pal[(bits >> (2 * i) & 3) as usize] }
}
fn alpha(b: &[u8]) -> [u8; 16] {
    let (a, c) = (b[0] as u32, b[1] as u32);
    let p: [u32; 8] = if a > c { std::array::from_fn(|i| match i { 0 => a, 1 => c, _ => ((8 - i as u32) * a + (i as u32 - 1) * c) / 7 }) } else { std::array::from_fn(|i| match i { 0 => a, 1 => c, 6 => 0, 7 => 255, _ => ((6 - i as u32) * a + (i as u32 - 1) * c) / 5 }) };
    let mut v = 0u64;
    for i in 0..6 { v |= (b[2 + i] as u64) << (8 * i) }
    std::array::from_fn(|i| p[(v >> (3 * i) & 7) as usize] as u8)
}

const P2: [u16; 64] = [
    0xCCCC, 0x8888, 0xEEEE, 0xECC8, 0xC880, 0xFEEC, 0xFEC8, 0xEC80, 0xC800, 0xFFEC, 0xFE80, 0xE800, 0xFFE8, 0xFF00, 0xFFF0, 0xF000, 0xF710, 0x008E, 0x7100, 0x08CE, 0x008C, 0x7310, 0x3100, 0x8CCE, 0x088C, 0x3110, 0x6666,
    0x366C, 0x17E8, 0x0FF0, 0x718E, 0x399C, 0xAAAA, 0xF0F0, 0x5A5A, 0x33CC, 0x3C3C, 0x55AA, 0x9696, 0xA55A, 0x73CE, 0x13C8, 0x324C, 0x3BDC, 0x6996, 0xC33C, 0x9966, 0x0660, 0x0272, 0x04E4, 0x4E40, 0x2720, 0xC936, 0x936C,
    0x39C6, 0x639C, 0x9336, 0x9CC6, 0x817E, 0xE718, 0xCCF0, 0x0FCC, 0x7744, 0xEE22,
];
const P3: [u32; 64] = [
    0xAA685050, 0x6A5A5040, 0x5A5A4200, 0x5450A0A8, 0xA5A50000, 0xA0A05050, 0x5555A0A0, 0x5A5A5050, 0xAA550000, 0xAA555500, 0xAAAA5500, 0x90909090, 0x94949494, 0xA4A4A4A4, 0xA9A59450, 0x2A0A4250, 0xA5945040, 0x0A425054,
    0xA5A5A500, 0x55A0A0A0, 0xA8A85454, 0x6A6A4040, 0xA4A45000, 0x1A1A0500, 0x0050A4A4, 0xAAA59090, 0x14696914, 0x69691400, 0xA08585A0, 0xAA821414, 0x50A4A450, 0x6A5A0200, 0xA9A58000, 0x5090A0A8, 0xA8A09050, 0x24242424,
    0x00AA5500, 0x24924924, 0x24499224, 0x50A50A50, 0x500AA550, 0xAAAA4444, 0x66660000, 0xA5A0A5A0, 0x50A050A0, 0x69286928, 0x44AAAA44, 0x66666600, 0xAA444444, 0x54A854A8, 0x95809580, 0x96969600, 0xA85454A8, 0x80959580,
    0xAA141414, 0x96960000, 0xAAAA1414, 0xA05050A0, 0xA0A5A5A0, 0x96000000, 0x40804080, 0xA9A8A9A8, 0xAAAAAA44, 0x2A4A5254,
];
const A2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2, 15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
];
const A3A: [u8; 64] = [
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15, 8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
];
const A3B: [u8; 64] = [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8, 15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];
const W2: [u32; 4] = [0, 21, 43, 64];
const W3: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const W4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
// subsets, partition bits, rotation bits, index-mode bits, colour bits, alpha bits, endpoint p-bits, shared p-bits, index bits, second index bits
const MODES: [[u32; 10]; 8] =
    [[3, 4, 0, 0, 4, 0, 1, 0, 3, 0], [2, 6, 0, 0, 6, 0, 0, 1, 3, 0], [3, 6, 0, 0, 5, 0, 0, 0, 2, 0], [2, 6, 0, 0, 7, 0, 1, 0, 2, 0], [1, 0, 2, 1, 5, 6, 0, 0, 2, 3], [1, 0, 2, 0, 7, 8, 0, 0, 2, 2], [1, 0, 0, 0, 7, 7, 1, 0, 4, 0], [2, 6, 0, 0, 5, 5, 1, 0, 2, 0]];

fn bc7(b: &[u8], out: &mut [[u8; 4]; 16]) {
    let v = u128::from_le_bytes(b[..16].try_into().unwrap());
    let mode = v.trailing_zeros();
    if mode > 7 { *out = [[0; 4]; 16]; return }
    let mut p = mode + 1;
    let mut get = |n: u32| -> u32 { if n == 0 { return 0 } let r = (v >> p) as u32 & ((1u32 << n) - 1); p += n; r };
    let [ns, pb, rb, ib, cb, ab, epb, spb, i1, i2] = MODES[mode as usize];
    let part = get(pb) as usize;
    let rot = get(rb);
    let isel = get(ib);
    let n = ns as usize * 2;
    let mut e = [[0u32; 4]; 6];
    for c in 0..3 { for x in e.iter_mut().take(n) { x[c] = get(cb) } }
    if ab > 0 { for x in e.iter_mut().take(n) { x[3] = get(ab) } }
    let mut pbits = [0u32; 6];
    let has = epb + spb > 0;
    if epb > 0 { for x in pbits.iter_mut().take(n) { *x = get(1) } }
    if spb > 0 { for s in 0..ns as usize { let x = get(1); pbits[2 * s] = x; pbits[2 * s + 1] = x } }
    for i in 0..n {
        for c in 0..4 {
            let bits = if c < 3 { cb } else { ab };
            if bits == 0 { e[i][c] = 255; continue }
            let (mut x, mut w) = (e[i][c], bits);
            if has { x = x << 1 | pbits[i]; w += 1 }
            x <<= 8 - w;
            e[i][c] = x | x >> w;
        }
    }
    let sub = |i: usize| -> usize { match ns { 2 => (P2[part] >> i & 1) as usize, 3 => (P3[part] >> (2 * i) & 3) as usize, _ => 0 } };
    let anchor = |i: usize| -> bool { i == 0 || (ns == 2 && i == A2[part] as usize) || (ns == 3 && (i == A3A[part] as usize || i == A3B[part] as usize)) };
    let a: [u32; 16] = std::array::from_fn(|i| get(if anchor(i) { i1 - 1 } else { i1 }));
    let z: [u32; 16] = if i2 > 0 { std::array::from_fn(|i| get(if i == 0 { i2 - 1 } else { i2 })) } else { a };
    let w = |bits: u32, i: u32| match bits { 2 => W2[i as usize], 3 => W3[i as usize], _ => W4[i as usize] };
    for i in 0..16 {
        let s = sub(i) * 2;
        let (wc, wa) = if i2 == 0 { let k = w(i1, a[i]); (k, k) } else if isel == 0 { (w(i1, a[i]), w(i2, z[i])) } else { (w(i2, z[i]), w(i1, a[i])) };
        let f = |c: usize, k: u32| ((e[s][c] * (64 - k) + e[s + 1][c] * k + 32) >> 6) as u8;
        let mut o = [f(0, wc), f(1, wc), f(2, wc), f(3, wa)];
        match rot { 1 => o.swap(3, 0), 2 => o.swap(3, 1), 3 => o.swap(3, 2), _ => {} }
        out[i] = o;
    }
}

/// fmt: 1 BC1, 3 BC3, 4 BC4, 5 BC5, 7 BC7, 8 BGRA, 9 grey
pub fn decode(fmt: u8, w: usize, h: usize, d: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 4];
    match fmt {
        8 => { for (o, i) in out.chunks_exact_mut(4).zip(d.chunks_exact(4)) { o.copy_from_slice(&[i[2], i[1], i[0], i[3]]) } return out }
        9 => { for (o, i) in out.chunks_exact_mut(4).zip(d) { o.copy_from_slice(&[*i, *i, *i, 255]) } return out }
        _ => {}
    }
    let sz = if fmt == 1 || fmt == 4 { 8 } else { 16 };
    let bw = (w + 3) / 4;
    let mut px = [[0u8; 4]; 16];
    for by in 0..(h + 3) / 4 {
        for bx in 0..bw {
            let o = (by * bw + bx) * sz;
            let Some(b) = d.get(o..o + sz) else { return out };
            match fmt {
                1 => color(b, &mut px, false),
                3 => { color(&b[8..], &mut px, true); let a = alpha(b); for i in 0..16 { px[i][3] = a[i] } }
                4 => { let a = alpha(b); for i in 0..16 { px[i] = [a[i], a[i], a[i], 255] } }
                5 => { let (r, g) = (alpha(b), alpha(&b[8..])); for i in 0..16 { px[i] = [r[i], g[i], 255, 255] } }
                _ => bc7(b, &mut px),
            }
            for y in 0..4.min(h - by * 4) {
                let n = 4.min(w - bx * 4);
                let at = ((by * 4 + y) * w + bx * 4) * 4;
                for x in 0..n { out[at + x * 4..at + x * 4 + 4].copy_from_slice(&px[y * 4 + x]) }
            }
        }
    }
    out
}
