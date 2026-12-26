// SPDX-License-Identifier: GPL-3.0-only
//! Plays the videos with the system's decoder, one worker thread per video.
use crate::audio::{self, Pcm};
use macroquad::miniquad::*;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};

pub struct Frame { pub t: f64, pub w: usize, pub h: usize, pub y: Vec<u8>, pub u: Vec<u8>, pub v: Vec<u8> }
/// Number of steps in which a frame is uploaded to the GPU.
const PARTS: usize = 2;
enum Msg { F(Frame), Loop, End }

pub struct Video {
    pub name: String, rx: Receiver<Msg>, stop: Arc<AtomicBool>, pcm: Arc<Mutex<Pcm>>, snd: u32, want_sound: bool,
    pub tex: Option<[TextureId; 3]>, /// texture that receives the next frame while the current one is shown, and how many of its parts are uploaded
    back: Option<[TextureId; 3]>, sent: usize, pub w: usize, pub h: usize, next: Option<Msg>,
    pub clock: f64, base: f64, last: f64, pub ended: bool, pub paused: bool, pub looped: bool, pub frame_no: usize, pub hold: bool,
}

impl Video {
    pub fn open(name: &str, looped: bool, sound: bool) -> Video {
        let (tx, rx) = sync_channel(3);
        let stop = Arc::new(AtomicBool::new(false));
        let pcm = Arc::new(Mutex::new(Pcm::default()));
        let (n, s, p) = (format!("mov/{name}.mp4"), stop.clone(), pcm.clone());
        #[cfg(target_os = "android")]
        crate::fs::manager();
        std::thread::spawn(move || { if imp::run(&n, looped, &tx, &s).is_none() { let _ = tx.send(Msg::End); } });
        if sound { let n = format!("mov/{name}.mp4"); std::thread::spawn(move || { imp::sound(&n, &p); p.lock().unwrap().done = true }); }
        Video { name: name.into(), rx, stop, pcm, snd: 0, want_sound: sound, tex: None, back: None, sent: 0, w: 0, h: 0, next: None, clock: 0.0, base: 0.0, last: 0.0, ended: false, paused: false, looped, frame_no: 0, hold: false }
    }
    pub fn ready(&self) -> bool { self.tex.is_some() }
    /// Advances the video and uploads the newest due frame.
    pub fn update(&mut self, dt: f64) {
        if self.tex.is_some() && !self.paused { self.clock += dt.min(0.25) }
        if self.paused || self.hold && self.tex.is_some() { return }
        let mut show = None;
        loop {
            if self.next.is_none() { self.next = self.rx.try_recv().ok() }
            match self.next.take() {
                Some(Msg::F(f)) => {
                    if self.tex.is_some() && self.base + f.t > self.clock { self.next = Some(Msg::F(f)); break }
                    self.last = f.t;
                    self.frame_no = (f.t * 24.0).round() as usize;
                    let first = self.tex.is_none() && show.is_none();
                    show = Some((f, std::mem::take(&mut self.sent)));
                    if first { break }
                }
                Some(Msg::Loop) => self.base += self.last + 1.0 / 24.0,
                Some(Msg::End) => { if self.clock >= self.base + self.last + 1.0 / 24.0 || self.tex.is_none() && show.is_none() { self.ended = true } else { self.next = Some(Msg::End) } break }
                None => break,
            }
        }
        let mut busy = false;
        if let Some((f, sent)) = show { busy = self.tex.is_none() || sent < PARTS; self.upload(&f, sent) }
        // upload the next frame in advance, one part per game frame, to spread the cost
        if !busy && self.tex.is_some() && self.sent < PARTS { match self.next.take() { Some(Msg::F(f)) => { self.part(&f, self.sent); self.sent += 1; self.next = Some(Msg::F(f)) } other => self.next = other } }
    }
    fn set(f: &Frame) -> [TextureId; 3] {
        let c = unsafe { macroquad::window::get_internal_gl().quad_context };
        let mk = |c: &mut dyn RenderingBackend, w: usize, h: usize, d: &[u8]| c.new_texture_from_data_and_format(d, TextureParams { width: w as u32, height: h as u32, format: TextureFormat::Alpha, ..Default::default() });
        [mk(c, f.w, f.h, &f.y), mk(c, f.w / 2, f.h / 2, &f.u), mk(c, f.w / 2, f.h / 2, &f.v)]
    }
    /// Uploads one part of a frame to the hidden texture.
    fn part(&mut self, f: &Frame, k: usize) {
        let t = *self.back.get_or_insert_with(|| Video::set(f));
        let c = unsafe { macroquad::window::get_internal_gl().quad_context };
        for (t, d, w, h) in [(t[0], &f.y, f.w, f.h), (t[1], &f.u, f.w / 2, f.h / 2), (t[2], &f.v, f.w / 2, f.h / 2)] {
            let (a, b) = (h * k / PARTS, h * (k + 1) / PARTS);
            c.texture_update_part(t, 0, a as i32, w as i32, (b - a) as i32, &d[a * w..b * w]);
        }
    }
    /// Shows a frame of which `sent` parts are already uploaded.
    fn upload(&mut self, f: &Frame, sent: usize) {
        if self.tex.is_none() {
            self.w = f.w; self.h = f.h;
            self.tex = Some(Video::set(f));
            if self.want_sound { self.snd = audio::play_pcm(&self.name, self.pcm.clone()) }
            return
        }
        for k in sent..PARTS { self.part(f, k) }
        std::mem::swap(&mut self.tex, &mut self.back);
    }
    pub fn pause(&mut self, p: bool) { self.paused = p; audio::pause(self.snd, p) }
    /// Seconds since the current playback of the video began.
    pub fn time(&self) -> f64 { self.clock }
}
impl Drop for Video {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        while self.rx.try_recv().is_ok() {}
        audio::stop(self.snd, 0.05);
        for t in [self.tex, self.back].into_iter().flatten() { let c = unsafe { macroquad::window::get_internal_gl().quad_context }; for x in t { c.delete_texture(x) } }
    }
}

fn send(tx: &SyncSender<Msg>, m: Msg, stop: &AtomicBool) -> bool { !stop.load(Ordering::Relaxed) && tx.send(m).is_ok() }

fn planes(d: &[u8], t: f64, w: usize, h: usize, stride: usize, slice: usize, semi: bool) -> Frame {
    let (cw, ch) = (w / 2, h / 2);
    let mut y = Vec::with_capacity(w * h);
    for r in 0..h { y.extend_from_slice(d.get(r * stride..r * stride + w).unwrap_or(&vec![16; w])) }
    let (mut u, mut v) = (vec![128u8; cw * ch], vec![128u8; cw * ch]);
    let o = stride * slice;
    for r in 0..ch {
        let (ur, vr) = (&mut u[r * cw..(r + 1) * cw], &mut v[r * cw..(r + 1) * cw]);
        if semi {
            if let Some(s) = d.get(o + r * stride..o + r * stride + cw * 2) { for x in 0..cw { ur[x] = s[x * 2]; vr[x] = s[x * 2 + 1] } }
        } else {
            let (cs, o2) = (stride / 2, o + (stride / 2) * (slice / 2));
            if let Some(s) = d.get(o + r * cs..o + r * cs + cw) { ur.copy_from_slice(s) }
            if let Some(s) = d.get(o2 + r * cs..o2 + r * cs + cw) { vr.copy_from_slice(s) }
        }
    }
    Frame { t, w, h, y, u, v }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::*;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::*;
    const VID: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    const AUD: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    unsafe fn reader(name: &str) -> Option<IMFSourceReader> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE).ok()?;
        let p = crate::fs::root().join(name);
        MFCreateSourceReaderFromURL(&HSTRING::from(p.as_os_str()), None).ok()
    }
    pub fn run(name: &str, looped: bool, tx: &SyncSender<Msg>, stop: &AtomicBool) -> Option<()> {
        unsafe {
            let r = reader(name)?;
            let ty = MFCreateMediaType().ok()?;
            ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
            ty.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12).ok()?;
            r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).ok()?;
            r.SetStreamSelection(VID, true).ok()?;
            r.SetCurrentMediaType(VID, None, &ty).ok()?;
            let size = |r: &IMFSourceReader| -> Option<(usize, usize, usize, usize)> {
                let t = r.GetCurrentMediaType(VID).ok()?;
                let s = t.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
                let (w, h) = ((s >> 32) as usize, (s & 0xFFFFFFFF) as usize);
                let mut a = MFVideoArea::default();
                let ok = t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, std::slice::from_raw_parts_mut(&mut a as *mut _ as *mut u8, std::mem::size_of::<MFVideoArea>()), None).is_ok();
                Some(if ok && a.Area.cx > 0 { (a.Area.cx as usize, a.Area.cy as usize, w, h) } else { (w, h, w, h) })
            };
            let (mut w, mut h, mut st, mut sl) = size(&r)?;
            loop {
                let (mut flags, mut ts, mut smp) = (0u32, 0i64, None);
                r.ReadSample(VID, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut smp)).ok()?;
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 { (w, h, st, sl) = size(&r)? }
                if let Some(s) = smp {
                    let b = s.ConvertToContiguousBuffer().ok()?;
                    let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
                    b.Lock(&mut p, None, Some(&mut n)).ok()?;
                    let d = std::slice::from_raw_parts(p, n as usize);
                    let real = if (n as usize) < st * sl * 3 / 2 { h } else { sl };
                    let f = planes(d, ts as f64 / 1e7, w, h, st, real, true);
                    let _ = b.Unlock();
                    if !send(tx, Msg::F(f), stop) { return Some(()) }
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    if !looped { send(tx, Msg::End, stop); return Some(()) }
                    if !send(tx, Msg::Loop, stop) { return Some(()) }
                    r.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(0i64)).ok()?;
                }
            }
        }
    }
    pub fn sound(name: &str, out: &Mutex<Pcm>) -> Option<()> {
        unsafe {
            let r = reader(name)?;
            r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).ok()?;
            r.SetStreamSelection(AUD, true).ok()?;
            let ty = MFCreateMediaType().ok()?;
            ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
            ty.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).ok()?;
            r.SetCurrentMediaType(AUD, None, &ty).ok()?;
            let ch = r.GetCurrentMediaType(AUD).ok()?.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2) as usize;
            loop {
                let (mut flags, mut smp) = (0u32, None);
                r.ReadSample(AUD, 0, None, Some(&mut flags), None, Some(&mut smp)).ok()?;
                if let Some(s) = smp {
                    let b = s.ConvertToContiguousBuffer().ok()?;
                    let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
                    b.Lock(&mut p, None, Some(&mut n)).ok()?;
                    let d = std::slice::from_raw_parts(p as *const f32, n as usize / 4);
                    out.lock().unwrap().data.extend(d.chunks_exact(ch).map(|c| [c[0], c[ch.min(2) - 1]]));
                    let _ = b.Unlock();
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { return Some(()) }
            }
        }
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use std::ffi::{c_char, c_void, CStr};
    #[repr(C)]
    #[derive(Default)]
    struct Info { offset: i32, size: i32, pts: i64, flags: u32 }
    type P = *mut c_void;
    #[link(name = "mediandk")]
    extern "C" {
        fn AMediaExtractor_new() -> P;
        fn AMediaExtractor_delete(e: P) -> i32;
        fn AMediaExtractor_setDataSourceFd(e: P, fd: i32, off: i64, len: i64) -> i32;
        fn AMediaExtractor_getTrackCount(e: P) -> usize;
        fn AMediaExtractor_getTrackFormat(e: P, i: usize) -> P;
        fn AMediaExtractor_selectTrack(e: P, i: usize) -> i32;
        fn AMediaExtractor_readSampleData(e: P, b: *mut u8, n: usize) -> isize;
        fn AMediaExtractor_getSampleTime(e: P) -> i64;
        fn AMediaExtractor_advance(e: P) -> bool;
        fn AMediaExtractor_seekTo(e: P, t: i64, mode: i32) -> i32;
        fn AMediaFormat_getString(f: P, k: *const c_char, o: *mut *const c_char) -> bool;
        fn AMediaFormat_getInt32(f: P, k: *const c_char, o: *mut i32) -> bool;
        fn AMediaFormat_getBuffer(f: P, k: *const c_char, o: *mut P, n: *mut usize) -> bool;
        fn AMediaFormat_setInt32(f: P, k: *const c_char, v: i32);
        fn AMediaFormat_delete(f: P) -> i32;
        fn AMediaCodec_createDecoderByType(m: *const c_char) -> P;
        fn AMediaCodec_configure(c: P, f: P, w: P, crypto: P, flags: u32) -> i32;
        fn AMediaCodec_start(c: P) -> i32;
        fn AMediaCodec_stop(c: P) -> i32;
        fn AMediaCodec_flush(c: P) -> i32;
        fn AMediaCodec_delete(c: P) -> i32;
        fn AMediaCodec_dequeueInputBuffer(c: P, us: i64) -> isize;
        fn AMediaCodec_getInputBuffer(c: P, i: usize, n: *mut usize) -> *mut u8;
        fn AMediaCodec_queueInputBuffer(c: P, i: usize, off: i64, n: usize, t: u64, fl: u32) -> i32;
        fn AMediaCodec_dequeueOutputBuffer(c: P, i: *mut Info, us: i64) -> isize;
        fn AMediaCodec_getOutputBuffer(c: P, i: usize, n: *mut usize) -> *mut u8;
        fn AMediaCodec_releaseOutputBuffer(c: P, i: usize, r: bool) -> i32;
        fn AMediaCodec_getOutputFormat(c: P) -> P;
    }
    extern "C" { fn close(fd: i32) -> i32; }
    struct Dec { ex: P, co: P, fd: i32 }
    impl Drop for Dec { fn drop(&mut self) { unsafe { if !self.co.is_null() { AMediaCodec_stop(self.co); AMediaCodec_delete(self.co); } AMediaExtractor_delete(self.ex); close(self.fd); } } }
    unsafe fn int(f: P, k: &CStr) -> Option<i32> { let mut v = 0; AMediaFormat_getInt32(f, k.as_ptr() as _, &mut v).then_some(v) }
    unsafe fn open(name: &str, kind: &str) -> Option<Dec> {
        let (fd, off, len) = crate::fs::open_fd(name)?;
        let mut d = Dec { ex: AMediaExtractor_new(), co: std::ptr::null_mut(), fd };
        if AMediaExtractor_setDataSourceFd(d.ex, fd, off, len) != 0 { return None }
        for i in 0..AMediaExtractor_getTrackCount(d.ex) {
            let f = AMediaExtractor_getTrackFormat(d.ex, i);
            let mut s: *const c_char = std::ptr::null();
            if AMediaFormat_getString(f, c"mime".as_ptr() as _, &mut s) && CStr::from_ptr(s as _).to_str().unwrap_or("").starts_with(kind) {
                AMediaExtractor_selectTrack(d.ex, i);
                d.co = AMediaCodec_createDecoderByType(s);
                if d.co.is_null() { AMediaFormat_delete(f); return None }
                if kind == "video/" { AMediaFormat_setInt32(f, c"color-format".as_ptr() as _, 0x7F420888) }
                let ok = AMediaCodec_configure(d.co, f, std::ptr::null_mut(), std::ptr::null_mut(), 0) == 0 && AMediaCodec_start(d.co) == 0;
                AMediaFormat_delete(f);
                return ok.then_some(d);
            }
            AMediaFormat_delete(f);
        }
        None
    }
    /// Layout of the three YUV planes, when the device reports it: (offset, pixel stride, row stride) each.
    unsafe fn layout(f: P) -> Option<[(usize, usize, usize); 3]> {
        let (mut p, mut n): (P, usize) = (std::ptr::null_mut(), 0);
        if !AMediaFormat_getBuffer(f, c"image-data".as_ptr() as _, &mut p, &mut n) || p.is_null() || n < 24 + 60 { return None }
        let v = std::slice::from_raw_parts(p as *const u8, n);
        let u = |i: usize| i32::from_ne_bytes([v[i * 4], v[i * 4 + 1], v[i * 4 + 2], v[i * 4 + 3]]);
        if u(0) != 1 || u(1) < 3 || u(5) != 8 { return None }
        let q = |k: usize| (u(6 + k * 5) as usize, u(7 + k * 5) as usize, u(8 + k * 5) as usize);
        let o = [q(0), q(1), q(2)];
        (o.iter().all(|x| x.1 > 0 && x.1 < 9 && x.2 > 0 && x.2 < 20000)).then_some(o)
    }
    fn described(d: &[u8], t: f64, w: usize, h: usize, l: &[(usize, usize, usize); 3]) -> Frame {
        let get = |(o, c, r): (usize, usize, usize), w: usize, h: usize, none: u8| {
            let mut v = Vec::with_capacity(w * h);
            for y in 0..h { let a = o + y * r; if c == 1 && a + w <= d.len() { v.extend_from_slice(&d[a..a + w]) } else { for x in 0..w { v.push(d.get(a + x * c).copied().unwrap_or(none)) } } }
            v
        };
        Frame { t, w, h, y: get(l[0], w, h, 16), u: get(l[1], w / 2, h / 2, 128), v: get(l[2], w / 2, h / 2, 128) }
    }
    /// Feeds one compressed sample; true once the end of the stream was sent.
    unsafe fn feed(d: &Dec, eos: bool) -> bool {
        if eos { return true }
        let i = AMediaCodec_dequeueInputBuffer(d.co, 2000);
        if i < 0 { return false }
        let mut cap = 0;
        let b = AMediaCodec_getInputBuffer(d.co, i as usize, &mut cap);
        let n = AMediaExtractor_readSampleData(d.ex, b, cap);
        if n < 0 { AMediaCodec_queueInputBuffer(d.co, i as usize, 0, 0, 0, 4); return true }
        AMediaCodec_queueInputBuffer(d.co, i as usize, 0, n as usize, AMediaExtractor_getSampleTime(d.ex).max(0) as u64, 0);
        AMediaExtractor_advance(d.ex);
        false
    }
    pub fn run(name: &str, looped: bool, tx: &SyncSender<Msg>, stop: &AtomicBool) -> Option<()> {
        unsafe {
            let d = open(name, "video/")?;
            let (mut w, mut h, mut st, mut sl, mut semi) = (0, 0, 0, 0, true);
            let mut map = None;
            let mut eos = false;
            loop {
                if stop.load(Ordering::Relaxed) { return Some(()) }
                eos = feed(&d, eos);
                let mut inf = Info::default();
                let i = AMediaCodec_dequeueOutputBuffer(d.co, &mut inf, 8000);
                if i == -2 || (i >= 0 && w == 0) {
                    let f = AMediaCodec_getOutputFormat(d.co);
                    w = int(f, c"width")? as usize; h = int(f, c"height")? as usize;
                    st = int(f, c"stride").filter(|v| *v > 0).unwrap_or(w as i32) as usize;
                    sl = int(f, c"slice-height").filter(|v| *v > 0).unwrap_or(h as i32) as usize;
                    if let (Some(a), Some(b)) = (int(f, c"crop-right"), int(f, c"crop-bottom")) { w = (a + 1 - int(f, c"crop-left").unwrap_or(0)) as usize; h = (b + 1 - int(f, c"crop-top").unwrap_or(0)) as usize }
                    semi = !matches!(int(f, c"color-format"), Some(19 | 20));
                    map = layout(f);
                    AMediaFormat_delete(f);
                }
                if i < 0 { continue }
                if inf.size > 0 {
                    let mut n = 0;
                    let b = AMediaCodec_getOutputBuffer(d.co, i as usize, &mut n);
                    let data = std::slice::from_raw_parts(b.add(inf.offset as usize), (n - inf.offset as usize).min(inf.size as usize));
                    let f = match &map { Some(m) => described(data, inf.pts as f64 / 1e6, w & !1, h & !1, m), None => planes(data, inf.pts as f64 / 1e6, w & !1, h & !1, st.max(w), sl.max(h), semi) };
                    AMediaCodec_releaseOutputBuffer(d.co, i as usize, false);
                    if !send(tx, Msg::F(f), stop) { return Some(()) }
                } else { AMediaCodec_releaseOutputBuffer(d.co, i as usize, false); }
                if inf.flags & 4 != 0 {
                    if !looped { send(tx, Msg::End, stop); return Some(()) }
                    if !send(tx, Msg::Loop, stop) { return Some(()) }
                    AMediaCodec_flush(d.co);
                    AMediaExtractor_seekTo(d.ex, 0, 0);
                    eos = false;
                }
            }
        }
    }
    pub fn sound(name: &str, out: &Mutex<Pcm>) -> Option<()> {
        unsafe {
            let d = open(name, "audio/")?;
            let mut ch = 2;
            let mut eos = false;
            loop {
                eos = feed(&d, eos);
                let mut inf = Info::default();
                let i = AMediaCodec_dequeueOutputBuffer(d.co, &mut inf, 8000);
                if i == -2 { let f = AMediaCodec_getOutputFormat(d.co); ch = int(f, c"channel-count").unwrap_or(2).max(1) as usize; AMediaFormat_delete(f); }
                if i < 0 { continue }
                let mut n = 0;
                let b = AMediaCodec_getOutputBuffer(d.co, i as usize, &mut n);
                let s = std::slice::from_raw_parts(b.add(inf.offset as usize) as *const i16, inf.size as usize / 2);
                out.lock().unwrap().data.extend(s.chunks_exact(ch).map(|c| [c[0] as f32 / 32768.0, c[ch.min(2) - 1] as f32 / 32768.0]));
                AMediaCodec_releaseOutputBuffer(d.co, i as usize, false);
                if inf.flags & 4 != 0 { return Some(()) }
            }
        }
    }
}
#[cfg(not(any(windows, target_os = "android")))]
mod imp {
    use super::*;
    pub fn run(_: &str, _: bool, _: &SyncSender<Msg>, _: &AtomicBool) -> Option<()> { None }
    pub fn sound(_: &str, _: &Mutex<Pcm>) -> Option<()> { None }
}
impl Video {
    /// Plays only the audio track of a video; returns the sound's id.
    pub fn sound_only(name: &str) -> u32 {
        let p = Arc::new(Mutex::new(Pcm::default()));
        #[cfg(target_os = "android")]
        crate::fs::manager();
        let (n, q) = (format!("mov/{name}.mp4"), p.clone());
        std::thread::spawn(move || { imp::sound(&n, &q); q.lock().unwrap().done = true });
        audio::play_pcm(name, p)
    }
}
