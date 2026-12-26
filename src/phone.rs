// SPDX-License-Identifier: GPL-3.0-only
//! Phone-only functions: display refresh rate and temperature. They do nothing on a computer.
use std::time::{Duration, Instant};

#[cfg(target_os = "android")]
mod imp {
    use macroquad::miniquad::native::android::{attach_jni_env, ACTIVITY};
    /// Requests a display refresh rate (0 = system default).
    pub fn rate(hz: i32) { unsafe {
        let env = attach_jni_env();
        let class = (**env).GetObjectClass.unwrap()(env, ACTIVITY);
        let mid = (**env).GetMethodID.unwrap()(env, class, c"setRate".as_ptr() as _, c"(I)V".as_ptr() as _);
        if !mid.is_null() { (**env).CallVoidMethod.unwrap()(env, ACTIVITY, mid, hz) }
        (**env).DeleteLocalRef.unwrap()(env, class);
    } }
    /// Android's thermal status: 0 = none, 1 = light, 2 = moderate, 3 and more = severe.
    pub fn heat() -> i32 { unsafe {
        let env = attach_jni_env();
        let class = (**env).GetObjectClass.unwrap()(env, ACTIVITY);
        let mid = (**env).GetMethodID.unwrap()(env, class, c"heat".as_ptr() as _, c"()I".as_ptr() as _);
        let r = if mid.is_null() { 0 } else { (**env).CallIntMethod.unwrap()(env, ACTIVITY, mid) };
        (**env).DeleteLocalRef.unwrap()(env, class);
        r
    } }
    pub fn say(s: &str) { if let Ok(c) = std::ffi::CString::new(s) { unsafe { macroquad::miniquad::native::android::console_info(c.as_ptr() as _) } } }
}
#[cfg(not(target_os = "android"))]
mod imp {
    pub fn rate(_: i32) {}
    pub fn heat() -> i32 { 0 }
    pub fn say(s: &str) { println!("{s}") }
}
pub use imp::*;
/// True on a phone, or on a computer started with the phone's render settings (tests).
pub fn small() -> bool { cfg!(target_os = "android") || { static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *T.get_or_init(|| std::env::var("ASMO_PHONE").is_ok()) } }
pub fn even() -> Option<f32> { static T: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new(); *T.get_or_init(|| std::env::var("ASMO_STEP").ok().and_then(|v| v.parse().ok())) }
/// Tests can disable the power savings, to compare images and speed with and without them.
pub fn saving() -> bool { static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *T.get_or_init(|| std::env::var("ASMO_WASTE").is_err()) }

/// Limits the frame rate and sleeps between frames.
pub struct Pace { next: Instant, cap: i32, pub calm: bool }
impl Pace {
    pub fn new() -> Pace { Pace { next: Instant::now(), cap: -1, calm: false } }
    /// 0 = follow the screen.
    pub fn set(&mut self, cap: i32) { if self.cap != cap { self.cap = cap; self.next = Instant::now(); rate(cap) } }
    pub fn rest(&mut self) {
        let cap = if self.calm { 30 } else { self.cap };
        if cap <= 0 { return }
        // wake up slightly early, so that vsync sets the exact moment
        let step = Duration::from_secs_f64(1.0 / cap as f64);
        let now = Instant::now();
        let early = Duration::from_micros(1500);
        if self.next > now + early { std::thread::sleep(self.next - now - early) }
        self.next = (self.next + step).max(Instant::now());
    }
}

/// Test log: what delayed a frame.
pub static WATCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub struct Late(Option<std::time::Instant>, &'static str, String);
pub fn late(what: &'static str, name: &str) -> Late {
    if WATCH.load(std::sync::atomic::Ordering::Relaxed) { Late(Some(std::time::Instant::now()), what, name.into()) } else { Late(None, what, String::new()) }
}
impl Drop for Late { fn drop(&mut self) { if let Some(t) = self.0 { let ms = t.elapsed().as_secs_f32() * 1000.0; if ms > 6.0 { say(&format!("late {ms:.0} ms {} {}", self.1, self.2)) } } } }
