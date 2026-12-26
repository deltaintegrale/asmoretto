// SPDX-License-Identifier: GPL-3.0-only
//! Decoder for Bink Audio files, written from the publicly known description of the format.
use std::f32::consts::PI;
use std::sync::Arc;

const N: usize = 2048;
const OVER: usize = 128;
const CF: [u32; 25] = [100, 200, 300, 400, 510, 630, 770, 920, 1080, 1270, 1480, 1720, 2000, 2320, 2700, 3150, 3700, 4400, 5300, 6400, 7700, 9500, 12000, 15500, 24500];
const RL: [usize; 16] = [2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15, 16, 32, 64];

struct Bits<'a> { b: &'a [u8], p: usize }
impl Bits<'_> {
    fn get(&mut self, n: usize) -> u32 {
        let mut r = 0u64;
        let s = self.p >> 3;
        for i in 0..5 { r |= (*self.b.get(s + i).unwrap_or(&0) as u64) << (8 * i) }
        let v = (r >> (self.p & 7)) as u32 & (((1u64 << n) - 1) as u32);
        self.p += n;
        v
    }
    fn float(&mut self) -> f32 {
        let e = self.get(5) as i32;
        let f = self.get(23) as f32 * 2f32.powi(e - 23);
        if self.get(1) == 1 { -f } else { f }
    }
}

struct Tables { tw: Vec<(f32, f32)>, pre: Vec<(f32, f32)>, rev: Vec<u16>, q: [f32; 96] }
fn tables() -> &'static Tables {
    static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let bits = N.trailing_zeros();
        Tables {
            tw: (0..N / 2).map(|i| { let a = 2.0 * PI * i as f32 / N as f32; (a.cos(), a.sin()) }).collect(),
            pre: (0..N).map(|i| { let a = PI * i as f32 / (2 * N) as f32; (0.5 * a.cos(), 0.5 * a.sin()) }).collect(),
            rev: (0..N as u32).map(|i| (i.reverse_bits() >> (32 - bits)) as u16).collect(),
            q: std::array::from_fn(|i| (i as f32 * 0.152_891_65).exp()),
        }
    })
}
/// x[n] = X0/2 + sum X[k] cos(pi k (2n+1) / 2N)
fn dct3(x: &mut [f32; N]) {
    let t = tables();
    let mut v = [(0f32, 0f32); N];
    for k in 0..N {
        let (a, b) = (x[k], if k == 0 { 0.0 } else { -x[N - k] });
        let (c, s) = t.pre[k];
        v[t.rev[k] as usize] = (a * c - b * s, a * s + b * c);
    }
    let mut len = 2;
    while len <= N {
        let (h, st) = (len / 2, N / len);
        for i in (0..N).step_by(len) {
            for j in 0..h {
                let (c, s) = t.tw[j * st];
                let (p, q) = (v[i + j], v[i + j + h]);
                let r = (q.0 * c - q.1 * s, q.0 * s + q.1 * c);
                v[i + j] = (p.0 + r.0, p.1 + r.1);
                v[i + j + h] = (p.0 - r.0, p.1 - r.1);
            }
        }
        len *= 2;
    }
    for i in 0..N / 2 { x[2 * i] = v[i].0; x[2 * i + 1] = v[N - 1 - i].0 }
}

pub struct Bink { d: Arc<Vec<u8>>, p: usize, pub ch: usize, pub rate: u32, pub looped: bool, pub total: u32, made: u32, bands: Vec<usize>, prev: [[f32; OVER]; 2], first: bool }

impl Bink {
    pub fn new(d: Arc<Vec<u8>>) -> Option<Bink> {
        if d.len() < 32 || &d[..4] != b"BKA1" { return None }
        let u = |o: usize| u32::from_le_bytes(d[o..o + 4].try_into().unwrap());
        let (rate, total) = (u(8), u(12));
        let half = (rate + 1) / 2;
        let mut nb = 1;
        while nb < 25 && half > CF[nb - 1] { nb += 1 }
        let mut bands = vec![2];
        for i in 1..nb { bands.push((CF[i - 1] as usize * N / half as usize) & !1) }
        bands.push(N);
        Some(Bink { ch: d[4].clamp(1, 2) as usize, looped: d[5] != 0, d, p: 16, rate, total, made: 0, bands, prev: [[0.0; OVER]; 2], first: true })
    }
    pub fn rewind(&mut self) { self.p = 16; self.made = 0; self.first = true }
    /// Decodes the next block and appends it as stereo pairs; false at the end.
    pub fn next(&mut self, out: &mut Vec<[f32; 2]>) -> bool {
        if self.made >= self.total { return false }
        let d = self.d.clone();
        loop {
            if self.p + 8 > d.len() { return false }
            if &d[self.p..self.p + 4] == b"SEEK" {
                let n = u16::from_le_bytes([d[self.p + 11], d[self.p + 12]]) as usize;
                // the header is followed by a table of n sizes; the first block marker sits right after it
                let mut q = self.p + 13 + n * 2;
                let end = (q + 64).min(d.len() - 2);
                q = q.saturating_sub(8);
                while q < end && !(d[q] == 0x99 && d[q + 1] == 0x99) { q += 1 }
                self.p = q;
            }
            if d[self.p] == 0x99 && d[self.p + 1] == 0x99 { break }
            self.p += 1;
        }
        let mut size = u16::from_le_bytes([d[self.p + 2], d[self.p + 3]]) as usize;
        self.p += 4;
        if size == 0xFFFF { size = u16::from_le_bytes([d[self.p], d[self.p + 1]]) as usize; self.p += 4 }
        let Some(frame) = d.get(self.p..self.p + size) else { return false };
        self.p += size;
        let mut b = Bits { b: frame, p: 2 };
        let t = tables();
        let root = 2.0 / ((N as f32).sqrt() * 32768.0);
        let nb = self.bands.len() - 1;
        let mut chans = [[0f32; N]; 2];
        for c in 0..self.ch {
            let x = &mut chans[c];
            x[0] = b.float() * root;
            x[1] = b.float() * root;
            let mut q = [0f32; 26];
            for v in q.iter_mut().take(nb) { *v = t.q[b.get(7).min(95) as usize] * root }
            let (mut k, mut i, mut cq) = (0, 2, q[0]);
            while i < N {
                let j = if b.get(1) == 1 { i + RL[b.get(4) as usize] * 8 } else { i + 8 }.min(N);
                let w = b.get(4) as usize;
                if w == 0 {
                    i = j;
                    while k < nb && self.bands[k] < i { cq = q[k]; k += 1 }
                } else {
                    let s = i;
                    while i < j { x[i] = b.get(w) as f32; i += 1 }
                    for v in s..j {
                        while k < nb && self.bands[k] <= v { cq = q[k]; k += 1 }
                        if x[v] != 0.0 { x[v] *= if b.get(1) == 1 { -cq } else { cq } }
                    }
                }
            }
            x[0] *= 2.0;
            dct3(x);
            if !self.first { for i in 0..OVER { let f = i as f32 / OVER as f32; x[i] = self.prev[c][i] * (1.0 - f) + x[i] * f } }
            self.prev[c].copy_from_slice(&x[N - OVER..]);
        }
        self.first = false;
        let n = (N - OVER).min((self.total - self.made) as usize);
        for i in 0..n { let l = chans[0][i]; out.push([l, if self.ch == 2 { chans[1][i] } else { l }]) }
        self.made += n as u32;
        true
    }
}
