// SPDX-License-Identifier: GPL-3.0-only
//! Asmoretto player: runs the data files made by port_to_apk.py.
mod audio;
mod bc;
mod bink;
mod duel;
mod fs;
mod game;
mod gfx;
mod menus;
mod pad;
mod phone;
mod room;
mod save;
mod search;
mod selftest;
mod ui;
mod video;
mod vm;
mod words;

use game::{Mode, G};
use macroquad::prelude::*;

#[derive(Default, Clone)]
struct Opt { shot: Option<String>, frames: u64, test: Option<String>, auto: bool, scene: String, level: i32, fast: f32, lang: Option<String>, limit: f64, stats: bool, mute: bool, every: f64, look: Vec<f32>, fingers: Vec<f32>, size: (i32, i32) }
fn options() -> Opt {
    let mut o = Opt { frames: 120, fast: 1.0, size: (1600, 900), ..Default::default() };
    let a: Vec<String> = std::env::args().skip(1).collect();
    // on a phone, test options are read from orders.txt in the app's own folder
    #[cfg(target_os = "android")]
    let a: Vec<String> = { let _ = a; std::fs::read_to_string(fs::save_dir().join("orders.txt")).unwrap_or_default().split_whitespace().map(|s| s.to_string()).collect() };
    let mut i = 0;
    while i < a.len() {
        let v = a.get(i + 1).cloned().unwrap_or_default();
        let mut two = true;
        match a[i].as_str() {
            "--screenshot" => o.shot = Some(v),
            "--self-test" => o.test = Some(v),
            "--frames" => o.frames = v.parse().unwrap_or(120),
            "--scene" => o.scene = v,
            "--level" => o.level = v.parse().unwrap_or(1),
            "--fast" => o.fast = v.parse().unwrap_or(1.0),
            "--lang" => o.lang = Some(v),
            "--limit" => o.limit = v.parse().unwrap_or(0.0),
            "--fingers" => o.fingers = v.split(|c| c == ',' || c == ';').filter_map(|x| x.parse().ok()).collect(),
            "--look" => o.look = v.split(',').filter_map(|x| x.parse().ok()).collect(),
            "--size" => { let q: Vec<i32> = v.split('x').filter_map(|x| x.parse().ok()).collect(); if q.len() == 2 { o.size = (q[0], q[1]) } }
            "--every" => o.every = v.parse().unwrap_or(0.0),
            "--stats" => { o.stats = true; two = false }
            "--auto" => { o.auto = true; two = false }
            "--mute" => { o.mute = true; two = false }
            _ => two = false,
        }
        i += if two { 2 } else { 1 };
    }
    o
}
pub fn exit(code: i32) -> ! {
    audio::set_muted(true);
    #[cfg(target_os = "android")]
    unsafe {
        // close the activity properly before exiting
        use macroquad::miniquad::native::android::{attach_jni_env, ACTIVITY};
        let env = attach_jni_env();
        let class = (**env).GetObjectClass.unwrap()(env, ACTIVITY);
        let mid = (**env).GetMethodID.unwrap()(env, class, c"finishAndRemoveTask".as_ptr() as _, c"()V".as_ptr() as _);
        (**env).CallVoidMethod.unwrap()(env, ACTIVITY, mid);
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    std::process::exit(code)
}
/// Android has no shared stack unwinder. The player aborts on a panic, so empty functions are enough for the linker.
#[cfg(target_os = "android")]
mod unwind {
    use std::ffi::c_void as V;
    #[no_mangle] extern "C" fn _Unwind_Backtrace(_: *mut V, _: *mut V) -> i32 { 5 }
    #[no_mangle] extern "C" fn _Unwind_GetDataRelBase(_: *mut V) -> usize { 0 }
    #[no_mangle] extern "C" fn _Unwind_GetTextRelBase(_: *mut V) -> usize { 0 }
    #[no_mangle] extern "C" fn _Unwind_GetIP(_: *mut V) -> usize { 0 }
    #[no_mangle] extern "C" fn _Unwind_GetIPInfo(_: *mut V, _: *mut i32) -> usize { 0 }
    #[no_mangle] extern "C" fn _Unwind_GetLanguageSpecificData(_: *mut V) -> *mut V { std::ptr::null_mut() }
    #[no_mangle] extern "C" fn _Unwind_GetRegionStart(_: *mut V) -> usize { 0 }
    #[no_mangle] extern "C" fn _Unwind_SetGR(_: *mut V, _: i32, _: usize) {}
    #[no_mangle] extern "C" fn _Unwind_SetIP(_: *mut V, _: usize) {}
    #[no_mangle] extern "C" fn _Unwind_DeleteException(_: *mut V) {}
    #[no_mangle] extern "C" fn _Unwind_RaiseException(_: *mut V) -> i32 { std::process::abort() }
    #[no_mangle] extern "C" fn _Unwind_Resume(_: *mut V) -> ! { std::process::abort() }
}

/// Keeps a test window in the background, without keyboard focus.
#[cfg(windows)]
mod quiet {
    use windows::Win32::Foundation::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use std::cell::Cell;
    thread_local! { static H: Cell<HHOOK> = const { Cell::new(HHOOK(std::ptr::null_mut())) }; static W: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) }; }
    unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        match code as u32 {
            HCBT_ACTIVATE | HCBT_SETFOCUS => return LRESULT(1),
            HCBT_CREATEWND => { if W.get().0.is_null() { W.set(HWND(w.0 as _)) } }
            _ => {}
        }
        CallNextHookEx(H.get(), code, w, l)
    }
    pub fn begin() { unsafe { if let Ok(h) = SetWindowsHookExW(WH_CBT, Some(hook), None, windows::Win32::System::Threading::GetCurrentThreadId()) { H.set(h) } } }
    pub fn settle() { unsafe { let _ = EnumThreadWindows(windows::Win32::System::Threading::GetCurrentThreadId(), Some(low), LPARAM(0)); } }
    unsafe extern "system" fn low(w: HWND, _: LPARAM) -> BOOL { let _ = SetWindowPos(w, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE); TRUE }
}
#[cfg(not(windows))]
mod quiet { pub fn begin() {} pub fn settle() {} }

pub fn start() {
    let o = options();
    let test = o.shot.is_some() || o.test.is_some() || o.auto || !o.scene.is_empty();
    if test { quiet::begin(); if std::env::var("ASMO_SAVE").is_err() { std::env::set_var("ASMO_SAVE", std::env::temp_dir().join("asmoretto-test")) } }
    let conf = macroquad::window::Conf { window_title: "Asmoretto".into(), window_width: o.size.0, window_height: o.size.1, high_dpi: true, sample_count: 1, fullscreen: cfg!(target_os = "android"), platform: macroquad::miniquad::conf::Platform { swap_interval: if test && o.shot.is_none() { Some(0) } else { None }, ..Default::default() }, ..Default::default() };
    macroquad::Window::from_config(conf, async move { play(o, test).await });
}
async fn play(o: Opt, test: bool) {
    if test { quiet::settle() }
    prevent_quit();
    rand::srand(if o.test.is_some() || phone::even().is_some() { 7 } else { (macroquad::miniquad::date::now() * 1000.0) as u64 });
    clear_background(BLACK); next_frame().await;
    let mut db = fs::json("db.json");
    if db.is_object() { db["films"] = fs::json("films.json") }
    if db.is_null() { loop { clear_background(BLACK); draw_text("The game's files are missing from this app.", 60.0, 100.0, 40.0, WHITE); next_frame().await } }
    audio::start();
    let mut g = G::new(db);
    if o.mute || o.shot.is_some() { audio::set_muted(true) }
    if let Some(l) = &o.lang { g.m.lang = l.clone(); g.m.lang_set = true; ui::set_language(l) }
    g.preload_hands();
    search::preload(&g);
    if test { g.m.lang_set = true }
    if let Some(f) = &o.test { while g.room.load() < 1.0 { next_frame().await } selftest::run(&mut g, f).await; exit(0) }
    if o.auto { g.auto = true; g.fast = o.fast; g.notes.trace = true; g.notes.picks = std::env::var("ASMO_PICKS").unwrap_or_default().split(',').filter_map(|x| x.parse().ok()).collect(); g.notes.limit = o.limit; }
    g.look.stats = o.stats; phone::WATCH.store(o.stats, std::sync::atomic::Ordering::Relaxed);
    g.every = o.every; g.fingers = o.fingers.chunks_exact(5).map(|c| (c[0] as u64, c[1] as u64, c[2] as u8, vec2(c[3], c[4]))).collect();
    if o.shot.is_some() { let n = o.frames; g.shot = Some((o.shot.clone().unwrap(), n)); }
    if !o.scene.is_empty() {
        while g.room.load() < 1.0 { next_frame().await }
        g.s = save::Save::fresh(false, o.level == 5);
        if o.level > 0 { g.s.level = o.level.clamp(1, 5) }
        g.frame = 0;
        if o.look.len() >= 5 {
            let v = &o.look;
            search::scene(&mut g, o.scene != "lose"); g.black.go(0.0, 0.0); g.mode = Mode::Search;
            if o.scene == "duel" { duel::scene(&mut g); g.board.go(0.0, 0.0) } else { g.pos = vec3(v[0], v[1], v[2]); g.yaw = v[3]; g.pitch = v[4] }
            loop { g.frame().await }
        }
        match o.scene.as_str() {
            "duel" => { g.mode = Mode::Duel; for h in 0..6 { g.m.seen.push(format!("HELP_0{h}0")) } }
            "search" => { search::scene(&mut g, true); search::begin(&mut g, true); g.mode = Mode::Search }
            "lose" => { search::scene(&mut g, false); search::begin(&mut g, false); g.mode = Mode::Search }
            "new" => { g.mode = Mode::Duel; g.fresh = true }
            "title" => {}
            "notice" => { menus::notice(&mut g).await; exit(0) }
            "continue" => { g.s = save::Save::load().resume(); g.resumed = g.s.stage == "search"; g.mode = if g.resumed { Mode::Search } else { Mode::Duel } }
            n => { duel::scene(&mut g); g.black.go(0.0, 0.0); let n = n.to_string(); if n.starts_with("ui-") { g.s.xp = 45; g.s.hand = vec![(1, 0), (2, 0), (3, 0)]; g.s.souls = vec!["DA_Soul_Ice".into()]; g.s.got = ["DA_Soul_Unique_Wrath01", "DA_Soul_Unique_Gluttony01", "DA_Soul_Common_Rejection01", "DA_Soul_Unique_Pride01", "DA_Soul_Unique_Charity01"].map(String::from).to_vec(); g.board.go(0.0, 0.0); menus::show_one(&mut g, &n[3..]).await; exit(0) } g.s.xp = 45; g.mode = Mode::Duel; g.run(&n).await; if !g.quit && !g.changed { println!("scene over"); exit(0) } }
        }
    }
    else if o.shot.is_none() && !o.auto { menus::boot(&mut g).await }
    let mut cut = true;
    loop {
        if g.mode == Mode::Title { g.quit = false; menus::title(&mut g).await; cut = true }
        if g.quit { cut = true }
        g.quit = false; g.frozen = false; g.skip = false; g.changed = false;
        while g.room.load() < 1.0 { g.frame().await }
        match g.mode {
            Mode::Duel => {
                if std::mem::take(&mut g.fresh) {
                    g.black.go(1.0, 0.0);
                    let hell = g.s.level == 5;
                    g.run(if hell { "CS_EVENT_CHALLENGE_000_00" } else { "CS_EVENT_000_00" }).await;
                    if g.quit { continue }
                    g.changed = false; g.control = false;
                    if hell { duel::scene(&mut g) }
                } else if cut { duel::scene(&mut g); g.black.go(1.0, 0.0) }
                cut = false;
                duel::run(&mut g).await
            }
            Mode::Search => {
                if cut { g.resumed = true; g.black.go(1.0, 0.0); g.run("CS_Search_Continue").await; if g.quit { continue } g.changed = false; }
                cut = false;
                search::run(&mut g).await
            }
            _ => {}
        }
    }
}
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn quad_main() { start(); }
