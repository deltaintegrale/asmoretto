// SPDX-License-Identifier: GPL-3.0-only
//! Sound mixer: streams the sounds, with fades and one volume per category.
use crate::bink::Bink;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub const RATE: u32 = 48000;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Se = 0, Voice = 1, Bgm = 2 }

/// Audio track of a video, filled by its decoder during playback.
#[derive(Default)]
pub struct Pcm { pub data: Vec<[f32; 2]>, pub done: bool }

enum Src { Bink(Bink), Pcm(Arc<Mutex<Pcm>>, usize) }
struct Voice { id: u32, name: String, kind: Kind, src: Src, buf: Vec<[f32; 2]>, at: usize, looped: bool, gain: f32, to: f32, step: f32, stop: bool, paused: bool, abyss: bool, played: u64 }

pub struct Mixer { v: Vec<Voice>, next: u32, pub vol: [f32; 3], pub bgm: f32, bgm_to: f32, bgm_step: f32, duck: f32, level: f32, echo: Vec<[f32; 2]>, ep: usize, pub muted: bool }
static MIX: OnceLock<Mutex<Mixer>> = OnceLock::new();
fn mix() -> &'static Mutex<Mixer> {
    MIX.get_or_init(|| Mutex::new(Mixer { v: vec![], next: 1, vol: [1.0; 3], bgm: 1.0, bgm_to: 1.0, bgm_step: 0.0, duck: 1.0, level: 0.0, echo: vec![[0.0; 2]; RATE as usize / 5], ep: 0, muted: false }))
}
fn m() -> std::sync::MutexGuard<'static, Mixer> { mix().lock().unwrap_or_else(|e| e.into_inner()) }

type Files = Mutex<(HashMap<String, Arc<Vec<u8>>>, Vec<String>, usize)>;
fn file(name: &str) -> Option<Arc<Vec<u8>>> {
    static C: OnceLock<Files> = OnceLock::new();
    let c = C.get_or_init(Default::default);
    if let Some(d) = c.lock().unwrap().0.get(name) { return Some(d.clone()) }
    let _l = crate::phone::late("sound", name);
    let d = Arc::new(crate::fs::read(&format!("snd/{name}.bka"))?);
    let mut g = c.lock().unwrap();
    g.2 += d.len();
    while g.2 > 24_000_000 && !g.1.is_empty() { let o = g.1.remove(0); if let Some(x) = g.0.remove(&o) { g.2 -= x.len() } }
    g.0.insert(name.into(), d.clone());
    g.1.push(name.into());
    Some(d)
}

/// Resamples a block to the mixer's sample rate.
fn respeed(b: &mut Vec<[f32; 2]>, rate: u32) {
    if b.len() < 2 { return }
    let n = (b.len() as f64 * RATE as f64 / rate as f64).round() as usize;
    let k = b.len() as f32 / n as f32;
    *b = (0..n).map(|i| { let x = i as f32 * k; let (a, t) = (x as usize, x.fract()); let (p, q) = (b[a.min(b.len() - 1)], b[(a + 1).min(b.len() - 1)]); [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t] }).collect();
}
/// Time of the last rendered frame. When it gets old (app in the background), the mixer outputs silence.
#[allow(dead_code)]
static ALIVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }
pub fn alive() { ALIVE.store(now(), std::sync::atomic::Ordering::Relaxed) }

impl Mixer {
    fn add(&mut self, name: &str, kind: Kind, src: Src, looped: bool, gain: f32, fade: f32) -> u32 {
        let id = self.next;
        self.next += 1;
        self.v.push(Voice { id, name: name.into(), kind, src, buf: vec![], at: 0, looped, gain: if fade > 0.0 { 0.0 } else { gain }, to: gain, step: if fade > 0.0 { gain / (fade * RATE as f32) } else { 1.0 }, stop: false, paused: false, abyss: false, played: 0 });
        id
    }
    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        out.fill([0.0; 2]);
        let mut talk = 0f32;
        for v in self.v.iter_mut() {
            if v.paused { continue }
            let base = self.vol[v.kind as usize];
            for o in out.iter_mut() {
                if v.at >= v.buf.len() {
                    v.buf.clear();
                    v.at = 0;
                    match &mut v.src {
                        Src::Bink(b) => { let fit = b.rate; if !b.next(&mut v.buf) { if v.looped { b.rewind(); if !b.next(&mut v.buf) { v.stop = true; v.gain = 0.0 } } else { v.stop = true; v.gain = 0.0 } } if fit != RATE { respeed(&mut v.buf, fit) } }
                        Src::Pcm(p, at) => {
                            let g = p.lock().unwrap_or_else(|e| e.into_inner());
                            let n = (g.data.len() - *at).min(1024);
                            if n > 0 { v.buf.extend_from_slice(&g.data[*at..*at + n]); *at += n } else if g.done { if v.looped && *at > 0 { *at = 0 } else { v.stop = true; v.gain = 0.0 } }
                        }
                    }
                    if v.buf.is_empty() { break }
                }
                let s = v.buf[v.at];
                v.at += 1;
                v.played += 1;
                if v.gain < v.to { v.gain = (v.gain + v.step).min(v.to) } else if v.gain > v.to { v.gain = (v.gain - v.step).max(v.to) }
                let g = v.gain * base * if v.kind == Kind::Bgm { self.bgm * self.duck } else { 1.0 };
                if v.kind == Kind::Voice { talk = talk.max(s[0].abs()) }
                if v.abyss { let e = &mut self.echo[self.ep]; let d = *e; *e = [(s[0] + d[1] * 0.55) * 0.6, (s[1] + d[0] * 0.55) * 0.6]; self.ep = (self.ep + 1) % self.echo.len(); o[0] += d[0] * g; o[1] += d[1] * g }
                o[0] += s[0] * g;
                o[1] += s[1] * g;
            }
        }
        let n = out.len() as f32;
        if self.bgm != self.bgm_to { let s = self.bgm_step * n; self.bgm = if self.bgm < self.bgm_to { (self.bgm + s).min(self.bgm_to) } else { (self.bgm - s).max(self.bgm_to) } }
        self.level = talk.max(self.level * 0.6);
        self.v.retain(|v| !(v.stop && v.gain <= 0.0));
        for o in out.iter_mut() { for c in o { *c = if self.muted { 0.0 } else { c.clamp(-1.0, 1.0) } } }
    }
}

pub fn has(name: &str) -> bool { file(name).is_some() }
pub fn play(name: &str, kind: Kind, gain: f32, fade: f32) -> u32 {
    let Some(d) = file(name) else { return 0 };
    let Some(b) = Bink::new(d) else { return 0 };
    let l = b.looped || kind == Kind::Bgm;
    m().add(name, kind, Src::Bink(b), l, gain, fade)
}
pub fn se(name: &str) -> u32 { play(name, Kind::Se, 1.0, 0.0) }
pub fn play_once(name: &str, kind: Kind) -> u32 { note(&format!("{kind:?} {name}"));
    let Some(b) = file(name).and_then(Bink::new) else { return 0 };
    m().add(name, kind, Src::Bink(b), false, 1.0, 0.0)
}
pub fn play_pcm(name: &str, p: Arc<Mutex<Pcm>>) -> u32 { m().add(name, Kind::Se, Src::Pcm(p, 0), false, 1.0, 0.0) }
pub fn length(name: &str) -> f32 { file(name).and_then(Bink::new).map(|b| b.total as f32 / b.rate as f32).unwrap_or(0.0) }
/// Changes the music, unless that track is already playing.
pub fn bgm(name: &str, fade_in: f32, fade_out: f32, looped: bool) { note(&format!("music {name}"));
    let old: Vec<(u32, bool)> = m().v.iter().filter(|v| v.kind == Kind::Bgm && !v.stop).map(|v| (v.id, v.name == name)).collect();
    if old.iter().any(|o| o.1) { return }
    for (id, _) in old { stop(id, fade_out) }
    if name.is_empty() { return }
    let id = play(name, Kind::Bgm, 1.0, fade_in);
    if let Some(v) = m().v.iter_mut().find(|v| v.id == id) { v.looped = looped }
}
fn note(s: &str) { static T: OnceLock<bool> = OnceLock::new(); if *T.get_or_init(|| std::env::var("ASMO_SND").is_ok()) { println!("[snd {:.2}] {s}", now() as f64 / 1000.0 % 1000.0) } }
pub fn bgm_volume(v: f32, dur: f32) { note(&format!("music volume {v} in {dur}")); let mut g = m(); g.bgm_to = v; if dur <= 0.0 { g.bgm = v } g.bgm_step = (g.bgm - v).abs() / (dur.max(0.001) * RATE as f32) }
pub fn bgm_name() -> String { m().v.iter().find(|v| v.kind == Kind::Bgm && !v.stop).map(|v| v.name.clone()).unwrap_or_default() }
pub fn stop(id: u32, fade: f32) {
    if let Some(v) = m().v.iter_mut().find(|v| v.id == id) { v.stop = true; v.to = 0.0; v.step = if fade > 0.0 { v.gain.max(0.001) / (fade * RATE as f32) } else { v.gain = 0.0; 1.0 } }
}
pub fn abyss(id: u32) { if let Some(v) = m().v.iter_mut().find(|v| v.id == id) { v.abyss = true } }
pub fn pause(id: u32, p: bool) { if let Some(v) = m().v.iter_mut().find(|v| v.id == id) { v.paused = p } }
pub fn stop_kind(kind: Kind, fade: f32) { note(&format!("stop {kind:?} in {fade}")); let ids: Vec<u32> = m().v.iter().filter(|v| v.kind == kind && !v.stop).map(|v| v.id).collect(); for i in ids { stop(i, fade) } }
pub fn stop_all(fade: f32) { for k in [Kind::Se, Kind::Voice, Kind::Bgm] { stop_kind(k, fade) } }
/// Id the next sound will get. Sounds started later have this id or a higher one.
pub fn mark() -> u32 { m().next }
/// Stops the sounds and voices started since `from`; music keeps playing.
pub fn stop_since(from: u32, fade: f32) { let ids: Vec<u32> = m().v.iter().filter(|v| v.id >= from && v.kind != Kind::Bgm && !v.stop).map(|v| v.id).collect(); for i in ids { stop(i, fade) } }
pub fn playing(id: u32) -> bool { m().v.iter().any(|v| v.id == id && !v.stop) }
/// Current loudness of the spoken line (drives the lip movement).
pub fn voice_level() -> f32 { m().level }
pub fn set_volumes(master: f32, se: f32, voice: f32, bgm: f32) { m().vol = [master * se, master * voice, master * bgm] }
pub fn set_muted(b: bool) { m().muted = b }
pub fn suspend(b: bool) { m().duck = if b { 0.0 } else { 1.0 } }

/// Runs the mixer without an audio device (used by the tests).
#[allow(dead_code)]
pub fn render_offline(sec: f32) -> Vec<[f32; 2]> { let mut o = vec![[0.0; 2]; (sec * RATE as f32) as usize]; for c in o.chunks_mut(480) { m().render(c) } o }

#[cfg(windows)]
pub fn start() {
    use windows::Win32::Media::Audio::*;
    std::thread::spawn(|| unsafe {
        const F: usize = 960;
        let fmt = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
        let mut h = HWAVEOUT::default();
        if waveOutOpen(Some(&mut h), WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL) != 0 {
            let mut f = vec![[0f32; 2]; F];
            loop { m().render(&mut f); std::thread::sleep(std::time::Duration::from_millis(20)) }
        }
        let mut bufs: Vec<(Vec<i16>, WAVEHDR)> = (0..4).map(|_| (vec![0i16; F * 2], WAVEHDR::default())).collect();
        for b in bufs.iter_mut() {
            b.1.lpData = windows::core::PSTR(b.0.as_mut_ptr() as *mut u8);
            b.1.dwBufferLength = (F * 4) as u32;
            waveOutPrepareHeader(h, &mut b.1, std::mem::size_of::<WAVEHDR>() as u32);
            b.1.dwFlags |= 1;
        }
        let mut f = vec![[0f32; 2]; F];
        loop {
            for b in bufs.iter_mut() {
                while { std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst); std::ptr::addr_of!(b.1.dwFlags).read_unaligned() & 1 == 0 } { std::thread::sleep(std::time::Duration::from_millis(3)) }
                m().render(&mut f);
                for (i, s) in f.iter().enumerate() { b.0[i * 2] = (s[0] * 32767.0) as i16; b.0[i * 2 + 1] = (s[1] * 32767.0) as i16 }
                b.1.dwFlags &= !1;
                waveOutWrite(h, &mut b.1, std::mem::size_of::<WAVEHDR>() as u32);
            }
        }
    });
}

#[cfg(target_os = "android")]
pub fn start() {
    use std::ffi::c_void;
    type Cb = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32) -> i32;
    #[link(name = "aaudio")]
    extern "C" {
        fn AAudio_createStreamBuilder(b: *mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_setSampleRate(b: *mut c_void, r: i32);
        fn AAudioStreamBuilder_setChannelCount(b: *mut c_void, r: i32);
        fn AAudioStreamBuilder_setFormat(b: *mut c_void, r: i32);
        fn AAudioStreamBuilder_setDataCallback(b: *mut c_void, cb: Cb, u: *mut c_void);
        fn AAudioStreamBuilder_openStream(b: *mut c_void, s: *mut *mut c_void) -> i32;
        fn AAudioStreamBuilder_delete(b: *mut c_void) -> i32;
        fn AAudioStream_requestStart(s: *mut c_void) -> i32;
        fn AAudioStream_getState(s: *mut c_void) -> i32;
        fn AAudioStream_close(s: *mut c_void) -> i32;
    }
    unsafe extern "C" fn cb(_: *mut c_void, _: *mut c_void, data: *mut c_void, n: i32) -> i32 {
        let out = std::slice::from_raw_parts_mut(data as *mut [f32; 2], n as usize);
        if now().saturating_sub(ALIVE.load(std::sync::atomic::Ordering::Relaxed)) > 700 { out.fill([0.0; 2]) } else { m().render(out) }
        0
    }
    // reopen the stream when headphones are plugged in or removed
    std::thread::spawn(|| unsafe {
        let mut s: *mut c_void = std::ptr::null_mut();
        loop {
            if !s.is_null() && matches!(AAudioStream_getState(s), 9..=13) { AAudioStream_close(s); s = std::ptr::null_mut() }
            if s.is_null() {
                let mut b = std::ptr::null_mut();
                if AAudio_createStreamBuilder(&mut b) == 0 {
                    AAudioStreamBuilder_setSampleRate(b, RATE as i32);
                    AAudioStreamBuilder_setChannelCount(b, 2);
                    AAudioStreamBuilder_setFormat(b, 2);
                    AAudioStreamBuilder_setDataCallback(b, cb, std::ptr::null_mut());
                    if AAudioStreamBuilder_openStream(b, &mut s) == 0 { AAudioStream_requestStart(s); } else { s = std::ptr::null_mut() }
                    AAudioStreamBuilder_delete(b);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    });
}
#[cfg(not(any(windows, target_os = "android")))]
pub fn start() { std::thread::spawn(|| { let mut f = vec![[0f32; 2]; 960]; loop { m().render(&mut f); std::thread::sleep(std::time::Duration::from_millis(20)) } }); }
