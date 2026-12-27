// SPDX-License-Identifier: GPL-3.0-only
//! Game state and the main frame loop.
use crate::audio::{self, Kind};
use crate::gfx::{self, Face};
use crate::room::{Cam, Extra, Room, What};
use crate::ui::{self, Pointer, Tree};
use crate::video::Video;
use crate::vm::Vm;
use macroquad::prelude::*;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A value that is interpolated to a target.
#[derive(Clone, Copy, Debug)]
pub struct Tw<T> { pub v: T, a: T, pub b: T, t: f32, d: f32 }
impl<T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f32, Output = T>> Tw<T> {
    pub fn new(v: T) -> Self { Tw { v, a: v, b: v, t: 1.0, d: 0.0 } }
    pub fn go(&mut self, b: T, d: f32) { self.a = self.v; self.b = b; self.t = 0.0; self.d = d; if d <= 0.0 { self.v = b; self.t = 1.0 } }
    pub fn step(&mut self, dt: f32) { if self.d > 0.0 && self.t < 1.0 { self.t = (self.t + dt / self.d).min(1.0); let k = self.t * self.t * (3.0 - 2.0 * self.t); self.v = self.a + (self.b - self.a) * k } }
    pub fn busy(&self) -> bool { self.d > 0.0 && self.t < 1.0 }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Title, Duel, Search, Over }
#[derive(Default)]
pub struct Talk { pub text: String, pub lines: Vec<String>, pub shown: f32, pub total: usize, pub auto: bool, pub voice: u32, pub hold: f32, pub on: bool, pub soul: bool, pub fade: f32, pub speed: f32, pub left: f32 }
pub struct Comic { pub on: bool, pub img: String, pub full: bool, pub film: Option<Rc<RefCell<Video>>>, pub off: Tw<Vec2>, pub zoom: Tw<f32>, pub black: Tw<f32>, pub skip: bool, pub pos: Option<Vec2>, pub overlay: String, pub flips: Vec<(String, Vec2, f32, f32)>, pub glow: Vec<(String, Vec2, f32, f32, f32)>, pub backdrop: String, pub key: bool }
pub struct Glass { pub drink: usize, pub x: f32, pub to: f32, pub label: String, pub open: bool, pub by: u8, pub t: f32, pub gone: f32, pub held: f32, pub id: usize, pub alcohol: Option<i32> }
/// Negative effect after a strong drink: delay, rise, hold and fall, in seconds.
const PULSE: [f32; 4] = [0.711, 0.435, 0.07, 0.835];
/// Characters per second of the hostess's text.
pub const LETTERS: f32 = 13.0;
/// How long a chosen glass stays raised before it is removed, in seconds.
pub const RAISED: f32 = 0.27;
#[derive(Default)]
pub struct Hands { pub anim: String, pub from: f32, pub max: usize, pub stay: bool, pub on: bool, /// 0 right hand, 1 left hand, 2 both
    pub sides: u8 }
#[derive(Clone, Copy, Default)]
pub struct Input { pub p: Pointer, pub tap: bool, pub back: bool, pub walk: Vec2, pub look: Vec2, pub act: bool }

pub struct G {
    pub db: Value, pub room: Room, pub mode: Mode, pub changed: bool, pub s: crate::save::Save, pub m: crate::save::Meta,
    pub eye: Tw<Vec3>, pub tip: Tw<f32>, pub aim: Option<usize>, pub cam: Cam, /// the camera without the drunk sway and with a slightly wider view: the room is rendered with it, and the sway is applied to the finished image
    pub base: Cam, pub off: Tw<Vec3>, pub rot: Tw<Vec3>, pub fov: Tw<f32>, pub shake: (f32, f32), pub pos: Vec3, pub yaw: f32, pub pitch: f32, pub seated: bool,
    pub black: Tw<f32>, pub white: Tw<f32>, pub white_col: Color, pub vig: Tw<f32>, pub drunk: Tw<f32>, pub drunk_on: bool, pub blur: (f32, f32), pub dark: Tw<f32>, pub noise: f32, /// time since the drink, strength
    pub nega: (f32, f32), pub blur3: Tw<f32>, /// phase of the drunk waves
    drift: f32,
    pub talk: Talk, pub comic: Comic, pub fam: Option<Rc<RefCell<Video>>>, pub fam_was: Option<Rc<RefCell<Video>>>, pub fam_next: Option<Rc<RefCell<Video>>>, pub fam_flip: Option<(String, String, f32)>, pub fam_side: Option<Vm>, pub fam_name: String, pub phase: i32, pub fam_in: bool, pub fam_sync: String,
    pub screen: Option<Rc<RefCell<Video>>>, pub screen_key: bool, pub screen_keep: bool, pub screen_flip: Option<(String, f32, f32, bool)>, pub screen_img: Option<(String, Vec2, f32, f32, Tw<f32>)>,
    /// place of the last chosen glass
    pub picked: usize,
    pub hands: Hands, pub glasses: Vec<Glass>, pub board: Tw<f32>, pub board_turn: Tw<f32>, pub shelf: Tw<f32>, pub shelf_drinks: Vec<usize>, /// bottles of the current turn
    pub deck: Vec<usize>, /// sideways position of the hanging shelf
    pub shelf_x: f32, /// what is pointed at: (bottle or else glass, index)
    pub point: Option<(bool, usize)>, /// the scoreboard turned round, and the drink on its back
    pub board_back: Tw<f32>, pub board_drink: usize, pub back_rt: RenderTarget, pub back_tree: Tree, pub score: [Tw<f32>; 4], pub tilt: Tw<f32>,
    pub hud: bool, pub hud_tree: Tree, pub coin_ui: bool, pub coin_shown: f32, pub coin_note: (i32, f32), pub belt: (String, f32), pub toast: f32, pub guide: String, pub flies: Vec<(Vec3, Vec3, f32)>, pub flies_on: bool, pub ending: Option<Tree>, pub ending_a: Tw<f32>,
    pub se: HashMap<String, u32>, pub abyss: bool, pub event_flags: HashSet<String>, pub actors: HashMap<String, (String, Mat4, f32, f32)>, pub control: bool, pub spots: bool, pub over_bonus: f32,
    pub input: Input, pub auto: bool, pub fast: f32, pub t: f64, pub dt: f32, pub frame: u64, pub rt: Option<RenderTarget>, pub edge: Option<RenderTarget>, pub glow: RenderTarget, pub look: Look, pub marked: Option<usize>, pub ghost: (String, Tw<f32>), pub focus: Tw<f32>, pub tune: Vec<f32>, pub plain: bool, pub board_rt: RenderTarget, pub board_tree: Tree, pub log: Vec<String>, pub pad: crate::pad::Pad, pub tally: (i32, i32, f32, f32), pub ask: Option<String>, pub fingers: Vec<(u64, u64, u8, Vec2)>, pub mute: bool, pub shot: Option<(String, u64)>, pub skip: bool, /// a decorative frame is around the screen, so coins and level sign move inwards (set again every frame)
    pub framed: bool, /// a card video is playing: show its skip button
    pub can_skip: bool, pub mouth: f32, pub talk_tree: Tree, pub win: bool, pub resumed: bool, pub quit: bool, pub locked: f32, pub frames: Vec<f32>, pub soul: String, pub spot_list: Vec<crate::search::Spot>, pub memo: Option<String>, pub in_fam_room: bool, pub death: Option<(String, f32)>, pub notes: crate::selftest::Notes, pub frozen: bool, pub skip_tree: Tree, pub real: f32, pub last_pos: Vec2, pub fresh: bool, pub every: f64, pub every_at: f64, pub lit: f32,
}
/// Camera positions of the seated player, taken from the game.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Seat { Bottles, Cards, Glasses, Board }
impl Seat {
    /// (position, pitch, field of view)
    pub fn place(self) -> (Vec3, f32, f32) { match self { Seat::Bottles => (vec3(0.0, 40.0, 170.0), 0.0, 70.0), Seat::Cards => (vec3(0.0, 84.5, 181.0), -16.0, 58.5), Seat::Glasses => (vec3(0.0, 2.0, 167.0), 0.0, 70.0), Seat::Board => (vec3(60.0, -63.0, 175.0), 0.0, 70.0) } }
}
/// Set while the "full screen" option is on: the image may be wider than 16:9.
static WIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Design size: 1080 units high and 1920 wide (16:9), or wider to match the screen in full-screen mode.
pub fn design() -> Rect { let w = if WIDE.load(std::sync::atomic::Ordering::Relaxed) { (1080.0 * screen_width() / screen_height().max(1.0)).clamp(1920.0, 2520.0).round() } else { 1920.0 }; Rect::new(0.0, 0.0, w, 1080.0) }
/// The centred 16:9 area used by windows and comic pages.
pub fn stage() -> Rect { let d = design(); Rect::new((d.w - 1920.0) / 2.0, 0.0, 1920.0, 1080.0) }
/// Position of the image in the window, in pixels; the rest is black.
pub fn view() -> Rect { let (w, h) = (screen_width(), screen_height()); let r = gfx::contain(design().w, 1080.0, Rect::new(0.0, 0.0, w, h)); Rect::new(r.x.round(), r.y.round(), r.w.round().max(16.0), r.h.round().max(9.0)) }

/// The rendered room image, reused until something in it changes, and the state of the automatic resolution.
pub struct Look { pub rt: Option<RenderTarget>, soft: Option<RenderTarget>, mask: Option<RenderTarget>, line: Option<RenderTarget>, halo: Option<RenderTarget>, key: u64, since: f32, cam: Option<Cam>, pub drawn: u64, drew: bool, pub stats: bool, seen: (u32, f32, f32, u64),
    step: usize, slow: f32, calm: f32, wait: f32, pub heat: i32, heat_at: f64, film: usize, still: f32, pace: crate::phone::Pace, /// FPS counter: frames and seconds since the last update, displayed value; duration of the last frame
    count: (u32, f32, i32), raw: f32, /// time since the room image was last composed, how often, and the time spent on each step
    shown: f32, bent: u64, pub cost: [f32; 4], drawn_n: u32 }
impl Look { fn new() -> Look { Look { rt: None, soft: None, mask: None, line: None, halo: None, key: 0, since: 9.0, cam: None, drawn: 0, drew: false, stats: false, seen: (0, 0.0, 0.0, 0), step: 0, slow: 0.0, calm: 0.0, wait: 30.0, heat: 0, heat_at: 0.0, film: 0, still: 0.0, pace: crate::phone::Pace::new(), count: (0, 0.0, 0), raw: 0.0, shown: 0.0, bent: 0, cost: [0.0; 4], drawn_n: 0 } } }
/// Automatic render scales, relative to the chosen resolution.
const STEPS: [f32; 4] = [1.0, 0.85, 0.7, 0.56];
/// Returns a render target of this size, recreated only when the size changes.
fn sheet(t: &mut Option<RenderTarget>, w: f32, h: f32, depth: bool, samples: i32, sharp: bool) -> RenderTarget {
    let (w, h) = ((w as u32).max(8), (h as u32).max(8));
    if t.as_ref().is_none_or(|r| r.texture.width() as u32 != w || r.texture.height() as u32 != h) {
        let r = render_target_ex(w, h, RenderTargetParams { sample_count: samples, depth });
        r.texture.set_filter(if sharp { FilterMode::Nearest } else { FilterMode::Linear });
        *t = Some(r);
    }
    t.clone().unwrap()
}
/// Runs one post-processing pass from `from` into `to`, keeping the orientation.
fn through(from: &Texture2D, to: &RenderTarget, m: &Material) {
    let (w, h) = (to.texture.width(), to.texture.height());
    let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, w, h));
    cam.render_target = Some(to.clone());
    set_camera(&cam);
    clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
    gl_use_material(m);
    draw_texture_ex(from, 0.0, 0.0, WHITE, DrawTextureParams { dest_size: Some(vec2(w, h)), flip_y: true, ..Default::default() });
    gl_use_default_material();
    set_default_camera();
}
impl G {
    pub fn new(db: Value) -> G {
        let room = Room::new(&db);
        ui::set_sprites(&db["sprites"]);
        let m = crate::save::Meta::load();
        ui::set_language(&m.lang);
        audio::set_volumes(m.vol[0], m.vol[1], m.vol[2], m.vol[3]);
        let board_rt = render_target(512, 512);
        let back_rt = render_target(664, 604);
        back_rt.texture.set_filter(FilterMode::Linear);
        board_rt.texture.set_filter(FilterMode::Linear);
        G {
            db, room, mode: Mode::Title, changed: false, s: Default::default(), m,
            eye: Tw::new(Seat::Bottles.place().0), tip: Tw::new(0.0), aim: None, cam: Cam { pos: Seat::Bottles.place().0, yaw: -90.0, pitch: 0.0, roll: 0.0, fov: 70.0 }, base: Cam { pos: Seat::Bottles.place().0, yaw: -90.0, pitch: 0.0, roll: 0.0, fov: 70.0 }, off: Tw::new(Vec3::ZERO), rot: Tw::new(Vec3::ZERO), fov: Tw::new(70.0), shake: (0.0, 0.0), pos: vec3(0.0, 0.0, 94.0), yaw: -90.0, pitch: 0.0, seated: true,
            black: Tw::new(1.0), white: Tw::new(0.0), white_col: WHITE, vig: Tw::new(0.4), drunk: Tw::new(0.0), drunk_on: false, blur: (0.0, 0.0), dark: Tw::new(0.0), noise: 0.0, nega: (0.0, 0.0), blur3: Tw::new(0.0), drift: 0.0,
            talk: Default::default(), comic: Comic { on: false, img: String::new(), full: false, film: None, off: Tw::new(Vec2::ZERO), zoom: Tw::new(1.0), black: Tw::new(0.0), skip: true, pos: None, overlay: String::new(), flips: vec![], glow: vec![], backdrop: String::new(), key: false },
            fam: None, fam_was: None, fam_next: None, fam_flip: None, fam_side: None, fam_name: String::new(), phase: 0, fam_in: false, fam_sync: String::new(), screen: None, screen_key: false, screen_keep: false, screen_flip: None, screen_img: None,
            picked: 0, hands: Default::default(), glasses: vec![], board: Tw::new(1.0), board_turn: Tw::new(0.0), shelf: Tw::new(1.0), shelf_drinks: vec![], deck: vec![], shelf_x: 0.0, point: None, board_back: Tw::new(0.0), board_drink: 0, back_rt, back_tree: Tree::new("WB_MainGame_Board_Drink"), score: [Tw::new(0.0), Tw::new(6.0), Tw::new(0.0), Tw::new(14.0)], tilt: Tw::new(0.0),
            hud: false, hud_tree: Tree::new("WB_MainGame"), coin_ui: false, coin_shown: 100.0, coin_note: (0, 0.0), belt: (String::new(), 0.0), toast: 0.0, guide: String::new(), flies: vec![], flies_on: false, ending: None, ending_a: Tw::new(0.0),
            se: HashMap::new(), abyss: false, event_flags: HashSet::new(), actors: HashMap::new(), control: false, spots: false, over_bonus: 0.0,
            input: Default::default(), auto: false, fast: 1.0, t: 0.0, dt: 0.016, frame: 0, rt: None, edge: None, glow: { let t = render_target(480, 270); t.texture.set_filter(FilterMode::Linear); t }, look: Look::new(), marked: None, ghost: (String::new(), Tw::new(0.0)), focus: Tw::new(0.0), plain: false, tune: std::env::var("ASMO_TUNE").unwrap_or_default().split(',').filter_map(|x| x.parse().ok()).collect(), board_rt, board_tree: Tree::new("WB_MainGame_Board"), log: vec![], pad: crate::pad::Pad::new(), tally: (0, 0, 0.0, 0.0), ask: None, fingers: vec![], mute: false, shot: None, skip: false, framed: false, can_skip: false, mouth: 0.0, talk_tree: Tree::new("WB_MainGame_DialogueText"), win: false, resumed: false, quit: false, locked: 0.0, frames: vec![], soul: String::new(), spot_list: vec![], memo: None, in_fam_room: false, death: None, notes: Default::default(), frozen: false, skip_tree: Tree::new("WB_Common_SkipButton"), real: 0.016, last_pos: Vec2::ZERO, fresh: false, every: 0.0, every_at: 0.0, lit: 0.0,
        }
    }
    pub fn asset(&self, n: &str) -> &Value { &self.db["assets"][n] }
    pub fn script(&self, n: &str) -> Value { self.db["scripts"][n].clone() }

    // ---- sound helpers ----
    pub fn se(&mut self, name: &str) -> u32 { self.se_as(name, "", false) }
    pub fn se_as(&mut self, name: &str, tag: &str, looped: bool) -> u32 {
        if name.is_empty() || self.skip { return 0 }
        let mut n = name.to_string();
        if let Some(c) = self.db["cues"][name].as_array() { if !c.is_empty() { n = c[rand::gen_range(0, c.len())].as_str().unwrap_or("").to_string() } }
        let k = if self.db["sounds"][&n][0].as_i64() == Some(1) { Kind::Voice } else { Kind::Se };
        let id = if audio::has(&n) { if looped { audio::play(&n, k, 1.0, 0.0) } else { audio::play_once(&n, k) } } else { 0 };
        if self.abyss { audio::abyss(id) }
        if !tag.is_empty() { self.se.insert(tag.into(), id); }
        id
    }
    /// Score count: one note per point, rising (or falling) from the first to the ninth.
    pub fn count_notes(&mut self, n: i32, dur: f32) { if n != 0 { let k = n.abs().min(12); self.tally = (n.signum() * k, 0, dur / k as f32, 0.0) } }
    fn tally_step(&mut self, dt: f32) {
        let (n, k, gap, left) = self.tally;
        if n == 0 { return }
        if left > 0.0 { self.tally.3 -= dt; return }
        self.se(&format!("Baccuhs_Number{}_{}", if n > 0 { "Up" } else { "Down" }, (k + 1).min(9)));
        self.tally = if k + 1 >= n.abs() { (0, 0, 0.0, 0.0) } else { (n, k + 1, gap, gap - dt) };
    }
    // ---- speech ----
    pub fn say(&mut self, key: &str, auto: bool, voice: Option<&str>, hold: f32, speed: f32) {
        audio::stop(self.talk.voice, 0.08);
        if key.is_empty() { self.talk.on = false; return }
        let text = ui::tr(key);
        let soul = voice == Some("TextType_SOUL");
        let v = if self.skip { 0 } else { match voice { Some("") => 0, Some(v) => if soul { audio::play("TextType_SOUL", Kind::Voice, 0.8, 0.0) } else { self.voice(v.trim_start_matches('#')) }, None => self.voice(key.trim_start_matches('#')) } };
        let lines: Vec<String> = text.split('\n').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let total = lines.iter().map(|l| l.chars().count()).sum();
        self.talk = Talk { text, lines, shown: 0.0, total, auto, voice: v, hold, on: true, soul, fade: self.talk.fade, speed: if speed > 0.0 { speed } else { 1.0 }, left: 0.0 };
        if soul { if let Some(x) = Some(v) { self.se.insert("soul".into(), x); } }
    }
    fn voice(&mut self, n: &str) -> u32 { if !audio::has(n) { return 0 } let id = audio::play_once(n, Kind::Voice); if self.abyss { audio::abyss(id) } id }
    pub fn talk_done(&self) -> bool { !self.talk.on || self.talk.shown >= self.talk.total as f32 && !audio::playing(self.talk.voice) }

    // ---- The hostess ----
    /// Picks her video for a mood, using the game's own tables.
    pub fn choose(&mut self, tag: &str) -> String {
        let (alc, lv, ten) = (self.s.fam_alcohol, self.table_level(), self.s.round > 0 && (self.s.round) % 10 == 0 && self.s.level == 5);
        let mut table = "CT_MovieSource_Fam_V3".to_string();
        let mut out = String::new();
        for _ in 0..4 {
            let rows = self.db["anims"][&table].as_array().cloned().unwrap_or_default();
            let hit = rows.iter().find(|r| {
                let t = r["tag"].as_array().map(|a| a.is_empty() || a.iter().any(|x| x == tag)).unwrap_or(true);
                let g = |k: &str, v: f64| { let q = &r[k]; !q.is_object() || (q["bNoMin"] == true || v >= q["Min"].as_f64().unwrap_or(0.0)) && (q["bNoMax"] == true || v <= q["Max"].as_f64().unwrap_or(0.0)) };
                let m = r["bIsMultipleOfTenRound"].as_str().unwrap_or("MatchAny");
                t && g("AlcoholCurrent", alc as f64) && g("CurrentGameLevel", lv as f64) && (m == "MatchAny" || (m == "MatchTrue") == ten)
            }).or(rows.iter().find(|r| r["tag"].as_array().map(|a| a.iter().any(|x| x == tag)).unwrap_or(true)));
            let Some(r) = hit else { break };
            if tag.contains("Idle") { if let Some(p) = r["phase"].as_f64() { self.phase = p as i32 } }
            let n = r["r"].as_str().unwrap_or("").to_string();
            if self.db["anims"].get(&n).is_some() { table = n } else { out = n; break }
        }
        out
    }
    pub fn table_level(&self) -> i32 { let r = self.round_info(); let t = r["FamTableLevel"].as_i64().unwrap_or(0) as i32; if t > 0 { t } else { self.s.level.min(4) } }
    pub fn round_info(&self) -> Value { let a = &self.asset(&format!("DA_GameLevel_0{}", self.s.level))["Rounds"]; let n = a.as_array().map(|a| a.len()).unwrap_or(1); a[((self.s.round - 1).max(0) as usize).min(n - 1)].clone() }
    /// Chooses an animation and opens its film in advance, so that it starts without delay; returns the name for `play_fam`.
    pub fn open_fam(&mut self, name: &str) -> String {
        let n = if name.starts_with("Tavern.") { self.choose(name) } else { name.to_string() };
        let d = self.asset(&n)["FamAnimationData"].clone();
        self.fam_next = d["MediaSource"].as_str().filter(|_| d["MediaPlayerOptions"]["Loop"] != "Enabled").map(|m| Rc::new(RefCell::new(Video::open(m, false, false))));
        n
    }
    /// Waits until the animation just started is on screen.
    pub async fn fam_on(&mut self) { let mut t = 0.0; while t < 1.0 && self.fam_flip.is_none() && self.fam.as_ref().is_some_and(|f| { let f = f.borrow(); !f.ready() && !f.ended }) { self.frame().await; t += self.dt } }
    pub fn play_fam(&mut self, name: &str, script: Option<&str>) -> f32 {
        let name = if name.starts_with("Tavern.") { self.choose(name) } else { name.to_string() };
        if name.is_empty() { return 0.0 }
        let a = self.asset(&name).clone();
        let d = &a["FamAnimationData"];
        let looped = d["MediaPlayerOptions"]["Loop"].as_str() == Some("Enabled");
        let sc = script.map(|s| s.to_string()).or(a["Script"].as_str().map(|s| s.to_string())).unwrap_or_default();
        self.fam_side = if sc.is_empty() || sc == "-" || self.skip { None } else { Some(Vm::new(&self.script(&sc))) };
        self.fam_name = name.clone();
        if let Some(m) = d["MediaSource"].as_str() {
            if looped && self.fam.as_ref().is_some_and(|f| f.borrow().name == m && !f.borrow().ended) { return 0.0 }
            if self.fam.as_ref().is_some_and(|f| f.borrow().ready()) { self.fam_was = self.fam.take() }
            let early = self.fam_next.take().filter(|f| f.borrow().name == m && !looped);
            if let Some(f) = &early { f.borrow_mut().update(0.0) }
            self.fam = Some(early.unwrap_or_else(|| Rc::new(RefCell::new(Video::open(m, looped, false)))));
            self.fam_flip = None;
            self.fam_sync = m.to_string();
            return if looped { 0.0 } else { self.db["films"][m].as_f64().unwrap_or(3.0) as f32 };
        }
        let g = |k: &str| d[k].as_str().unwrap_or("").to_string();
        let (f, b) = (g("FlipbookFront"), g("FlipbookBack"));
        let (f, b) = if f.is_empty() && b.is_empty() { let mut v: Vec<String> = d.as_object().into_iter().flatten().filter_map(|(_, v)| v.as_str()).filter(|s| s.starts_with("PF_") || s.starts_with("FP_")).map(|s| s.to_string()).collect(); v.sort(); (v.iter().find(|s| s.contains("FRONT")).or(v.first()).cloned().unwrap_or_default(), v.iter().find(|s| s.contains("BACK")).cloned().unwrap_or_default()) } else { (f, b) };
        if !f.is_empty() || !b.is_empty() { let (n, fps) = self.room.flip_len(if f.is_empty() { &b } else { &f }); self.fam_flip = Some((f, b, 0.0)); return n as f32 / fps.max(1.0) }
        0.0
    }
    pub fn level(&mut self, n: &str, on: bool) { self.room.level(n, on) }
    /// Switches the lights and fog of the duel or of the exploration.
    pub fn lights(&mut self, which: &str) {
        for l in ["Light_MainGame_Backup", "Light_MainGame", "Light_Search_Backup", "Light_Search", "Light_Event000", "Fog_MainGame", "Fog_Seach_Win", "Fog_Seach_Lose", "Fog_Event000", "LV_Sandbox_SearchMode_Fam"] { self.room.level(l, false) }
        for l in ["LV_Sandbox_MainGame", "GamePlay", "Env", "Prop", "InteractObject", "LV_Sandbox_Opening_Env", "LV_Sandbox_Opening_Prop"] { self.room.level(l, true) }
        self.plain = !matches!(which, "duel" | "search" | "lose");
        match which { "duel" => { self.room.level("Light_MainGame_Backup", true); self.room.level("Fog_MainGame", true) } "search" => { self.room.level("Light_Search_Backup", true); self.room.level("Fog_Seach_Win", true) } "lose" => { self.room.level("Light_Search_Backup", true); self.room.level("Fog_Seach_Lose", true) } _ => {} }
    }
    pub fn coins(&mut self, n: i32) { let o = self.s.coins; self.s.coins = (o + n).clamp(0, 999); self.coin_note = (self.s.coins - o, 1.6); }
    pub fn drink(&self, id: usize) -> &Value { self.asset(&format!("DA_Drink_{id:04}")) }
    pub fn drink_alcohol(&self, id: usize) -> i32 { if id == 120 { self.s.fam_alcohol.clamp(1, 99) } else { self.drink(id)["Alcohol"].as_i64().unwrap_or(0) as i32 } }

    // ---- one frame ----
    fn read_input(&mut self) {
        let d = design();
        let v0 = view();
        let k = d.w / v0.w;
        let conv = |v: Vec2| (v - vec2(v0.x, v0.y)) * k;
        let mut p = Pointer { hover: !cfg!(target_os = "android"), ..Default::default() };
        let (mx, my) = mouse_position();
        p.pos = conv(vec2(mx, my));
        p.down = is_mouse_button_down(MouseButton::Left);
        p.pressed = is_mouse_button_pressed(MouseButton::Left);
        p.released = is_mouse_button_released(MouseButton::Left);
        p.start = if p.pressed { p.pos } else { self.input.p.start };
        let mut i = Input { p, ..Default::default() };
        i.tap = p.released && (p.pos - p.start).length() < 40.0 || is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter);
        i.back = is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Back);
        i.act = is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Space);
        let key = |a, b| is_key_down(a) || is_key_down(b);
        i.walk = vec2(key(KeyCode::D, KeyCode::Right) as i32 as f32 - key(KeyCode::A, KeyCode::Left) as i32 as f32, key(KeyCode::W, KeyCode::Up) as i32 as f32 - key(KeyCode::S, KeyCode::Down) as i32 as f32);
        if self.control {
            crate::pad::read(self, &mut i);
        } else { self.pad.clear(); if !self.fingers.is_empty() { crate::pad::press(self, &mut i) } crate::pad::guard(self, &mut i.p); if !i.p.released && !is_key_pressed(KeyCode::Space) && !is_key_pressed(KeyCode::Enter) { i.tap = false } }
        self.last_pos = self.input.p.pos;
        self.input = i;
    }
    fn update(&mut self) {
        if self.frozen { return }
        let dt = self.dt;
        for t in [&mut self.fov, &mut self.black, &mut self.white, &mut self.vig, &mut self.drunk, &mut self.dark, &mut self.board, &mut self.board_turn, &mut self.board_back, &mut self.shelf, &mut self.tilt, &mut self.focus, &mut self.tip, &mut self.ending_a, &mut self.blur3, &mut self.comic.black, &mut self.comic.zoom] { t.step(dt) }
        for t in &mut self.score { t.step(dt) }
        self.tally_step(dt);
        self.ghost.1.step(dt); self.off.step(dt); self.eye.step(dt); self.rot.step(dt); self.comic.off.step(dt);
        if let Some(i) = &mut self.screen_img { i.4.step(dt) }
        self.shake.0 = (self.shake.0 - dt).max(0.0); self.blur.0 = (self.blur.0 - dt).max(0.0); if self.nega.1 > 0.0 { let was = self.nega.0; self.nega.0 += dt; if was < PULSE[0] && self.nega.0 >= PULSE[0] { audio::play("DrinkingReaction", audio::Kind::Se, 0.6, 0.0); } if self.nega.0 > PULSE.iter().sum() { self.nega.1 = 0.0 } }
        self.belt.1 = (self.belt.1 - dt).max(0.0); self.toast = (self.toast - dt).max(0.0); self.coin_note.1 = (self.coin_note.1 - dt).max(0.0); self.locked = (self.locked - dt).max(0.0); self.over_bonus = (self.over_bonus - dt).max(0.0);
        self.coin_shown += (self.s.coins as f32 - self.coin_shown) * (dt * 6.0).min(1.0);
        self.room.time += dt;
        self.drift = (self.drift + dt * [0.1, 0.13, 0.16, 0.2, 0.2][(self.drunk.v.clamp(0.0, 4.0)) as usize]) % 1000.0;
        let vd = dt as f64;
        for v in [&self.fam, &self.screen, &self.comic.film].into_iter().flatten() { v.borrow_mut().update(vd) }
        if let Some(f) = &self.screen { if f.borrow().ended && !self.screen_keep { self.screen = None } }
        if let Some(f) = &mut self.fam_flip { f.2 += dt }
        if let Some(f) = &mut self.screen_flip { f.1 += dt }
        for g in &mut self.glasses { g.t += dt; g.x += (g.to - g.x) * (dt * 9.0).min(1.0); if g.gone > 0.0 { g.gone += dt } if g.held > 0.0 { g.held += dt } }
        if self.hands.on { self.hands.from += dt * 24.0; if self.hands.from as usize >= self.hands.max && !self.hands.stay { self.hands.on = false } }
        if let Some(mut v) = self.fam_side.take() { if !v.side(self) && self.fam_side.is_none() { self.fam_side = Some(v) } }
        // speech
        let t = &mut self.talk;
        if t.on {
            t.shown = (t.shown + dt * LETTERS * t.speed * self.m.text_speed).min(t.total as f32 + 1.0);
            if t.soul && t.shown >= t.total as f32 { audio::stop(t.voice, 0.05) }
            if t.auto && t.shown >= t.total as f32 && !audio::playing(t.voice) { t.left += dt; if t.left > 1.2 + t.hold { t.on = false } }
        }
        t.fade = (t.fade + if t.on { dt * 6.0 } else { -dt * 5.0 }).clamp(0.0, 1.0);
        self.mouth = audio::voice_level();
        if self.flies_on { for _ in 0..2 { let r = || rand::gen_range(-1.0f32, 1.0); if self.flies.len() < 130 { self.flies.push((vec3(r() * 60.0, -170.0 + r() * 20.0, 110.0 + r() * 20.0), vec3(r() * 14.0, r() * 8.0, 22.0 + r() * 12.0), 0.0)) } } }
        for f in &mut self.flies { f.0 += f.1 * dt; f.2 += dt }
        self.flies.retain(|f| f.2 < 3.0);
        for a in self.actors.values_mut() { a.2 += dt }
        for s in &mut self.spot_list { if s.gone > 0.0 { s.gone += dt } }
        // the scoreboard shows the drink that is pointed at on its back
        let seen = self.point.and_then(|(b, i)| if b { self.shelf_drinks.get(i).copied() } else { self.glasses.get(i).filter(|x| x.open && x.gone == 0.0).map(|x| x.drink) });
        if let Some(d) = seen { self.board_drink = d }
        let to = if seen.is_some() { 1.0 } else { 0.0 };
        if self.board_back.b != to { if self.board_back.busy() { audio::play("RotateBoard", audio::Kind::Se, 1.0, 0.0); } self.board_back.go(to, 0.25) }
        // camera
        let (mut pos, yaw, pitch) = if self.seated { (self.eye.v, -90.0, self.tip.v) } else { (self.pos + vec3(0.0, 0.0, if self.pos.z < -200.0 { 46.0 } else { 86.0 }), self.yaw, self.pitch) };
        let c0 = Cam { pos, yaw, pitch, roll: 0.0, fov: 90.0 };
        let (f, r, _) = Cam { pitch: 0.0, ..c0 }.axes();
        let o = self.off.v;
        pos += f * o.x + r * o.y + vec3(0.0, 0.0, o.z);
        let rt = self.rot.v;
        let (mut sx, mut sy) = (0.0, 0.0);
        if self.shake.0 > 0.0 { let a = self.shake.1 * (self.shake.0 * 3.0).min(1.0); let t = self.t as f32; sy = ((t * 63.0).sin() * 0.6 + (t * 41.0 + 1.3).sin() * 0.4) * a; sx = (t * 37.0).sin() * a * 0.15 }
        let d = if self.drunk_on { self.drunk.v } else { 0.0 };
        let w = self.t as f32;
        self.cam = Cam { pos: pos + r * sx + vec3(0.0, 0.0, sy), yaw: yaw + rt.y + (w * 0.7).sin() * d * 0.35, pitch: c0.pitch + rt.x + (w * 0.53).cos() * d * 0.25, roll: rt.z + (w * 0.41).sin() * d * 0.5, fov: self.fov.v };
        self.base = Cam { yaw: yaw + rt.y, pitch: c0.pitch + rt.x, roll: rt.z, ..self.cam };
        self.base.fov = 2.0 * ((self.fov.v.to_radians() / 2.0).tan() * self.margin()).atan().to_degrees();
        if !crate::phone::saving() { self.base = self.cam }
    }
    /// How much wider the room must be rendered so that the sway never shows its edges.
    fn margin(&self) -> f32 {
        let d = if self.drunk_on && crate::phone::saving() { self.drunk.v.max(self.drunk.b).ceil() } else { 0.0 };
        if d <= 0.0 { return 1.0 }
        let r = design();
        let aspect = r.w / r.h;
        let o = Cam { pos: Vec3::ZERO, yaw: 0.0, pitch: 0.0, roll: 0.0, fov: 58.5 };
        let mut far = 1.0f32;
        for k in 0..32 { let g = |b: i32| if k >> b & 1 == 1 { 1.0f32 } else { -1.0 }; let c = Cam { yaw: g(0) * d * 0.35, pitch: g(1) * d * 0.25, roll: g(2) * d * 0.5, ..o }; let m = c.onto(&o, aspect); let q = vec4(g(3), g(4), 1.0, 0.0); let z = m[2].dot(q); far = far.max((m[0].dot(q) / z).abs()).max((m[1].dot(q) / z).abs()) }
        far + 0.002
    }
    /// Current strength of the negative effect after a strong drink, from 0 to 1.
    pub fn pulse(&self) -> f32 {
        let ease = |x: f32| 1.0 - (x * std::f32::consts::FRAC_PI_2).cos();
        self.beat(PULSE, ease, ease)
    }
    /// One part of that effect: `s` = delay, rise, hold and fall; `up` and `down` are its curves.
    fn beat(&self, s: [f32; 4], up: fn(f32) -> f32, down: fn(f32) -> f32) -> f32 {
        let t = self.nega.0 - s[0];
        if self.nega.1 <= 0.0 || t <= 0.0 { return 0.0 }
        if t < s[1] { up(t / s[1]) } else { 1.0 - down(((t - s[1] - s[2]) / s[3]).clamp(0.0, 1.0)) }
    }
    /// Red/blue channel offset and zoom after a strong drink; both end before the negative does.
    fn split(&self) -> (f32, f32) {
        let (up, down) = (|x: f32| 1.0 - (1.0 - x).powi(3), |x: f32| 1.0 - (1.0 - x).powi(2));
        (self.beat([PULSE[0], 0.26, 0.03, 0.4], up, down), self.beat([PULSE[0], 0.05, 0.0, 0.5], up, down))
    }
    /// Moves the seated camera to one of the table views.
    pub fn sit(&mut self, how: Seat, d: f32) { let (p, t, f) = how.place(); self.eye.go(p, d); self.tip.go(t, d); self.fov.go(f, d) }
    /// Draws a number with the game's digit sprites in the 3D room: `c` = centre, `h` = height.
    fn stand_number(&mut self, s: &str, c: Vec3, h: f32, hot: bool, a: f32) {
        let n = s.chars().count() as f32;
        for (i, ch) in s.chars().enumerate() {
            let k = match ch { '-' => if hot { 23 } else { 22 }, '?' => if hot { 21 } else { 10 }, c => c.to_digit(10).unwrap_or(0) + if hot { 11 } else { 0 } };
            let x = (i as f32 - (n - 1.0) / 2.0) * h * 0.78;
            let q = (self.t as f32 * 1.7 + c.x * 0.13 + i as f32).sin();
            self.room.extra.push(Extra { m: Mat4::from_translation(c + vec3(x, 0.0, q * 0.35)) * Mat4::from_rotation_y((q * 2.5).to_radians()) * Mat4::from_scale(vec3(h * 317.0 / 438.0, 1.0, h)), what: What::Tex(format!("T2DA_Number#{k}")), tint: [1.0, 1.0, 1.0, a], order: 12.0 });
        }
    }
    /// Finds the bottle or the opened glass under the pointer. Without a mouse, the last touched one stays pointed at.
    pub fn point_at(&mut self, d: Rect, p: Pointer, bottles: bool) {
        if !(p.hover || p.down) { return }
        let hit = |x: f32, w: f32, z0: f32, z1: f32| match (self.cam.project(vec3(x - w, -140.0, z1), d.w / d.h), self.cam.project(vec3(x + w, -140.0, z0), d.w / d.h)) { (Some(a), Some(b)) => p.pos.x >= a.x * d.w && p.pos.x < b.x * d.w && p.pos.y >= a.y * d.h && p.pos.y < b.y * d.h, _ => false };
        let mut to = None;
        if bottles && self.shelf.v < 0.5 { to = (0..self.shelf_drinks.len()).find(|i| hit((*i as f32 - 1.0) * 15.0 + self.shelf_x, 7.5, 157.0, 208.0)).map(|i| (true, i)) }
        if to.is_none() { to = self.glasses.iter().position(|g| g.open && g.gone == 0.0 && hit(g.x, 10.0, 119.0, 152.0)).map(|i| (false, i)) }
        self.point = to;
    }
    fn draw_board(&mut self) {
        let s = self.score;
        let c = |v: f32| (v.round() as i32).to_string();
        let t = &mut self.board_tree;
        for (p, a, b, n) in [("Score_Fam", 0, 1, "#SYS_05BTN_BOARD_000"), ("Score_Player", 2, 3, "#SYS_05BTN_BOARD_010")] {
            t.text(&format!("{p}/TextBlock_Name"), n); t.text(&format!("{p}/TextBlock_Score"), &c(s[a].v)); t.text(&format!("{p}/TextBlock_MAX"), &c(s[b].v));
        }
        let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, 512.0, 512.0));
        cam.render_target = Some(self.board_rt.clone());
        set_camera(&cam);
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        gfx::set_scale(1.0);
        self.board_tree.draw(Rect::new(0.0, 0.0, 512.0, 512.0), Pointer::default());
        if self.board_back.v > 0.0 {
            let (n, i) = { let a = self.drink(self.board_drink); (a["DrinkName"].as_str().unwrap_or("").to_string(), a["Icon"].as_str().unwrap_or("").to_string()) };
            let t = &mut self.back_tree;
            t.text("TextBlock_Name", &n); t.text("TextBlock_Plus", ""); t.n("Image_67").image(&i);
            let mut cam = Camera2D::from_display_rect(Rect::new(0.0, 0.0, 664.0, 604.0));
            cam.render_target = Some(self.back_rt.clone());
            set_camera(&cam);
            clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
            self.back_tree.draw(Rect::new(0.0, 0.0, 664.0, 604.0), Pointer::default());
        }
        set_default_camera();
    }
    fn draw_room(&mut self) {
        let (w, h) = self.look_size();
        let wide = self.margin();
        let (w, h) = ((w * wide).round(), (h * wide).round());
        let phone = crate::phone::small();
        sheet(&mut self.rt, w, h, true, if phone || self.m.quality == 0 { 1 } else { 4 }, false);
        let same = self.edge.as_ref().is_some_and(|e| e.texture.width() == w && e.texture.height() == h);
        sheet(&mut self.edge, w, h, true, 1, true);
        self.room.grade = self.m.quality.clamp(0, 2) as usize;
        self.room.cast = self.m.shadows;
        // move the scoreboard and the shelf out of view when not needed
        let up = |v: f32| Mat4::from_translation(vec3(0.0, 0.0, v));
        let bp = vec3(71.06, -170.88, 170.0);
        let turn = Mat4::from_translation(bp) * Mat4::from_rotation_z((self.board_turn.v * -29.0).to_radians()) * Mat4::from_axis_angle(vec3(0.57, -0.82, 0.0).normalize(), (self.tilt.v * 14.0).to_radians()) * Mat4::from_rotation_z(self.board_back.v * std::f32::consts::PI) * Mat4::from_translation(-bp);
        let front = self.board_back.v < 0.5;
        let b = up(self.board.v * 200.0) * turn;
        let on = self.board.v < 0.99;
        self.room.over.insert("StaticMeshActor_0@".into(), (false, Mat4::IDENTITY));
        for i in 0..self.room.items.len() { let it = &mut self.room.items[i]; if it.class == "BP_Board" && !it.name.starts_with('$') { it.name = format!("${}", it.name); it.actor = "$Board".into() } if it.class == "BP_DrinkBoard" && it.actor != "$Shelf" { it.actor = "$Shelf".into() } if it.class.contains("InteractObject") { it.actor = format!("?{}", it.actor.trim_start_matches('?')) } }
        self.room.over.insert("$Board".into(), (!on, b));
        for (n, x) in [("$LiquidMesh_Left", 0), ("$LiquidMesh_Right", 2)] {
            let v = (self.score[x].v / self.score[x + 1].v.max(1.0)).clamp(0.0, 1.0);
            let base = if x == 0 { vec3(54.11, -181.54, 150.5) } else { vec3(86.87, -158.59, 150.5) };
            for it in self.room.items.iter_mut().filter(|i| i.name == n) { let r = it.m; let mut m = r; m.z_axis = vec4(0.0, 0.0, v.max(0.001), 0.0); m.w_axis = base.extend(1.0); it.m = m }
        }
        self.room.over.insert("$Shelf".into(), (self.shelf.v > 0.99, Mat4::from_translation(vec3(self.shelf_x, 0.0, (self.shelf.v - 1.0) * 150.0))));
        // one skull eye opens for every glass the hostess has emptied towards her next rule
        self.room.skip = vec!["$RuleIcon_Right".into(), "SM_GodRays".into()];
        for (k, n) in ["Left", "Right", "Center"].iter().enumerate() { if self.s.gauge <= k as i32 { for p in ["$EyeMesh_", "$EyeHalo_"] { self.room.skip.push(format!("{p}{n}")) } } }
        if on && front { if let Some(n) = self.s.rules.first().and_then(|r| self.asset(&format!("DA_FamSkillItem_{r:04}"))["Icon"].as_str().map(|x| x.to_string())).filter(|n| n.starts_with("RuleIcon")) { if let Some(m) = self.room.items.iter().find(|i| i.name == "$RuleIcon_Right").map(|i| i.m) {
            self.room.extra.push(Extra { m: b * Mat4::from_cols(m.x_axis * 100.0, vec4(-0.5736, 0.8192, 0.0, 0.0), m.y_axis * -100.0, m.w_axis), what: What::Tex(n), tint: [1.0; 4], order: 6.0 });
        } } }
        // bottles on the hanging shelf, each with its strength above it
        if self.shelf.v < 0.99 {
            let z = self.shelf.v * 150.0;
            self.room.extra.push(Extra { m: Mat4::from_translation(vec3(self.shelf_x, -112.0, 190.0)) * Mat4::from_scale(vec3(84.0, 1.0, 118.0)), what: What::Tex("~T_LevelLook_Smoke_L2".into()), tint: [1.0, 0.68, 0.80, 0.34 * (1.0 - self.shelf.v)], order: 1.0 });
            for (i, id) in self.shelf_drinks.clone().into_iter().enumerate() {
                let x = (i as f32 - 1.0) * 15.0 + self.shelf_x;
                let near = self.point == Some((true, i));
                let big = if near { 1.3 } else { 1.0 };
                let v = self.drink_alcohol(id) * crate::duel::factor(self);
                let pic = self.drink(id)["Icon"].as_str().unwrap_or("").to_string();
                let at = vec3(x, -140.0, 185.0 + z);
                if id >= 50 && id != 120 { let k = 1.0 + 0.04 * (self.t as f32 * 2.2 + x).sin(); self.room.extra.push(Extra { m: Mat4::from_translation(at + vec3(0.0, -1.0, -4.0)) * Mat4::from_scale(vec3(60.0 * k, 1.0, 60.0 * k)), what: What::Tex("T_BOTTLE_Aura".into()), tint: [1.0, 1.0, 1.0, 0.75], order: 9.0 }) }
                self.room.extra.push(Extra { m: Mat4::from_translation(at + vec3(0.0, if near { 1.5 } else { 0.0 }, 0.0)) * Mat4::from_scale(vec3(60.0 * big, 1.0, 60.0 * big)), what: What::Tex(pic), tint: [1.0; 4], order: 10.0 });
                self.stand_number(&v.to_string(), vec3(x, if near { -137.0 } else { -139.0 }, 200.0 + z), 10.2 * big, near, 1.0);
            }
        }
        if self.fam.as_ref().is_some_and(|f| f.borrow().ready()) || self.fam_flip.is_some() { self.fam_was = None }
        self.room.fam = if self.seated || self.fam_in { self.fam_was.clone().or(self.fam.clone()) } else { None };
        if let Some(e) = self.mouth_card() { self.room.extra.push(e) }
        let see = crate::search::things(self);
        self.room.hot = crate::search::marks(self);
        self.room.extra.extend(see);
        if on {
            let x = vec3(0.8192, 0.5736, 0.0);
            let m = b * Mat4::from_cols((x * 38.4).extend(0.0), vec4(-0.5736, 0.8192, 0.0, 0.0), vec4(0.0, 0.0, -38.4, 0.0), (bp + vec3(-0.5736, 0.8192, 0.0) * 4.0 + vec3(0.0, 0.0, 5.0)).extend(1.0));
            if front { self.room.extra.push(Extra { m, what: What::Own(self.board_rt.texture.raw_miniquad_id()), tint: [1.0; 4], order: 5.0 }) } else {
                let m = b * Mat4::from_cols((x * -664.0 * 0.046875).extend(0.0), vec4(0.5736, -0.8192, 0.0, 0.0), vec4(0.0, 0.0, -604.0 * 0.046875, 0.0), (bp - vec3(-0.5736, 0.8192, 0.0) * 2.0).extend(1.0));
                self.room.extra.push(Extra { m, what: What::Own(self.back_rt.texture.raw_miniquad_id()), tint: [1.0; 4], order: 5.0 })
            }
        }
        if let Some((f, b, t)) = &self.fam_flip {
            if self.fam_in || self.seated {
                for (k, n) in [b, f].iter().enumerate() { if !n.is_empty() { let fr = self.room.frame_of(n, *t, false); self.room.extra.push(Extra { m: Mat4::from_translation(vec3(0.0, -200.0 + k as f32 * 0.5, 170.1)) * Mat4::from_scale(vec3(0.075, 1.0, 0.075)), what: What::Flip(n.to_string(), fr), tint: [1.0; 4], order: k as f32 }) } }
                self.room.fam = None;
            }
        }
        for i in 0..self.glasses.len() {
            let g = &self.glasses[i];
            if g.gone > RAISED + 0.15 { continue }
            let up = g.gone.max(g.held);
            let (n, fr) = if up > 0.0 && (up < 0.375 || g.gone > 0.0) { ("PF_GLASS_A_TYPEA_SELECT", self.room.frame_of("PF_GLASS_A_TYPEA_SELECT", up, false)) } else if up > 0.0 { ("PF_GLASS_A_TYPEB", self.room.frame_of("PF_GLASS_A_TYPEB", up - 0.375, true)) } else { ("PF_GLASS_A_TYPEA_LOOP", self.room.frame_of("PF_GLASS_A_TYPEA_LOOP", g.t + g.id as f32 * 0.3, true)) };
            let a = (g.t * 5.0).min(1.0) * (1.0 - (g.gone - RAISED) / 0.1).clamp(0.0, 1.0);
            let near = if g.by == 1 { 10.0 * (g.gone / RAISED).min(1.0) } else { 0.0 };
            let hot = self.aim == Some(i) || self.point == Some((false, i));
            let less = (g.open || !g.label.is_empty()) && g.alcohol.is_some_and(|v| v < 0);
            let tint = if less { [0.45, 0.75, 1.3, a] } else if hot { [2.0, 1.685, 1.685, a] } else { [1.0, 1.0, 1.0, a] };
            let text = if g.open { g.alcohol.map(|v| v.to_string()).unwrap_or("?".into()) } else if !g.label.is_empty() { g.label.clone() } else { "?".into() };
            let (x, gone) = (g.x, g.gone);
            self.room.extra.push(Extra { m: Mat4::from_translation(vec3(x, -140.0 + near, 131.0)) * Mat4::from_scale(vec3(0.025, 1.0, 0.025)), what: What::Flip(n.into(), fr), tint, order: 9.0 });
            let words = !self.glasses[i].label.is_empty() && text.parse::<i32>().is_err();
            if gone < RAISED + 0.1 && !words { self.stand_number(&text, vec3(x, -139.0 + near, 146.6), 10.2, hot || gone > 0.0, a) }
        }
        for (n, a) in &self.actors { let (tex, m, t, van) = a; let al = if *van > 0.0 { (1.0 - (t - van) * 2.6).clamp(0.0, 1.0) } else { 1.0 }; let _ = n; self.room.extra.push(Extra { m: *m, what: if tex.starts_with("PF_") { What::Flip(tex.clone(), self.room.frame_of(tex, *t, true)) } else { What::Tex(tex.clone()) }, tint: [1.0, 1.0, 1.0, al], order: 8.0 }) }
        let rt = self.rt.clone().unwrap();
        self.room.gain = if self.seated { self.tune.get(3).copied().unwrap_or(0.026) } else { self.tune.first().copied().unwrap_or(0.026) };
        let dim = if self.plain && !self.seated { 4.0 } else { match (self.look() == 1, self.seated) { (true, false) => 20.0, (true, true) => 14.0, (false, false) => 9.0, _ => 3.0 } };
        self.room.amb = vec3(0.35, 0.3, 0.38) * self.tune.get(1).copied().unwrap_or(dim);
        let walk = !self.seated;
        self.room.haze.y = if walk { self.tune.get(6).copied().unwrap_or(60.0) } else { 54.93 }; self.room.fog.w = if walk { self.tune.get(7).copied().unwrap_or(800.0) } else { 830.0 };
        let aspect = w as f32 / h as f32;
        unsafe {
            let mut gl = get_internal_gl();
            gl.flush();
            self.room.settle();
            self.room.shadows();
            self.room.mirrors(&self.base, aspect, vec2(w, h), walk && self.m.mirror && self.m.quality > 0);
            if self.room.outlines_due(&self.base, vec2(w, h), !same) {
                gl.quad_context.begin_pass(self.edge.as_ref().map(|e| e.render_pass.raw_miniquad_id()), miniquad::PassAction::clear_color(0.5, 0.5, 1.0, 1.0));
                self.room.outline_pass(&self.base, aspect);
                gl.quad_context.end_render_pass();
            }
            if !self.room.hot.is_empty() {
                let m = sheet(&mut self.look.mask, w / 2.0, h / 2.0, true, 1, false);
                gl.quad_context.begin_pass(Some(m.render_pass.raw_miniquad_id()), miniquad::PassAction::clear_color(0.0, 0.0, 0.0, 0.0));
                self.room.mask_pass(&self.base, aspect, self.edge.as_ref().unwrap().texture.raw_miniquad_id(), m.texture.size());
                gl.quad_context.end_render_pass();
            }
            let keep = (phone || self.m.quality == 0) && crate::phone::saving();
            self.room.picture(&self.base, aspect, rt.texture.raw_miniquad_id(), rt.render_pass.raw_miniquad_id(), vec2(w, h), keep);
        }
        if !self.room.hot.is_empty() { self.draw_marks(w, h) }
    }
    /// Outline and wide glow around the objects that can be examined.
    fn draw_marks(&mut self, w: f32, h: f32) {
        let mask = self.look.mask.clone().unwrap();
        let line = sheet(&mut self.look.line, w / 2.0, h / 2.0, false, 1, false);
        let halo = sheet(&mut self.look.halo, w / 6.0, h / 6.0, false, 1, false);
        let head = "#version 100
precision highp float; varying highp vec2 uv; varying lowp vec4 color; uniform sampler2D Texture; uniform sampler2D Edge; uniform vec4 A;
";
        // silhouette edges and inner folds
        let one = "float deep(vec4 e){ return (e.b + e.a / 255.0) * 4000.0; }
void main(){ vec4 m = texture2D(Texture, uv); vec4 lo = vec4(9.0), hi = vec4(0.0); vec4 e0 = texture2D(Edge, uv); float z = deep(e0), f = 0.0;
 for (int i = 0; i < 8; i++) { float k = float(i) * 0.7854; vec2 o = vec2(cos(k), sin(k)) * A.xy * 1.5; vec4 s = texture2D(Texture, uv + o); lo = min(lo, s); hi = max(hi, s); vec4 e = texture2D(Edge, uv + o); f = max(f, max(step(min(30.0, 5.0 + z * 0.02), abs(deep(e) - z)), smoothstep(0.24, 0.36, length(e.rg - e0.rg)))); }
 float s = max(clamp((hi.a - lo.a) * 1.2, 0.0, 1.0), 0.85 * f * m.a); gl_FragColor = vec4(hi.rgb * s, 1.0); }";
        let two = "void main(){ vec3 s = vec3(0.0); float n = 0.0; for (int i = 0; i < 28; i++) { float k = float(i) * 2.39996, r = sqrt((float(i) + 0.5) / 28.0); float w = 1.2 - r; s += texture2D(Texture, uv + vec2(cos(k), sin(k)) * r * A.xy).rgb * w; n += w; } gl_FragColor = vec4(min(s / n * 2.6, vec3(1.0)), 1.0); }";
        let f4 = [("A", UniformType::Float4)];
        if let Some(m) = gfx::effect("line", &format!("{head}{one}"), &f4, &["Edge"]) {
            m.set_uniform("A", vec4(2.0 / 1080.0 * h / w, 2.0 / 1080.0, 0.0, 0.0));
            m.set_texture("Edge", self.edge.as_ref().unwrap().texture.clone());
            through(&mask.texture, &line, &m);
        }
        if let Some(m) = gfx::effect("halo", &format!("{head}{two}"), &f4, &[]) {
            m.set_uniform("A", vec4(26.0 / 1080.0 * h / w, 26.0 / 1080.0, 0.0, 0.0));
            through(&line.texture, &halo, &m);
        }
    }
    /// Render size of the room: the chosen height, reduced automatically when the phone is slow or hot.
    fn look_size(&self) -> (f32, f32) {
        let v = view();
        let full = if self.m.lines > 0 { self.m.lines as f32 } else { STEPS[self.look.step] * match self.m.quality { 2 if crate::phone::small() => 1080.0, 2 => v.h, 1 => 900.0, _ => 720.0 } };
        let h = full.min(v.h).round();
        ((h * v.w / v.h).round(), h)
    }
    /// Colour grading of the current level, or of the first level when the option is off.
    fn look(&self) -> i32 { if self.plain || !self.m.filter { 1 } else { self.table_level() } }
    /// Renders the room again only when something in it has changed.
    fn refresh(&mut self) {
        use std::hash::{Hash, Hasher};
        let (w, h) = self.look_size();
        let mut k = std::collections::hash_map::DefaultHasher::new();
        (w as i32, h as i32, self.m.quality, self.m.filter, self.m.shadows, self.m.mirror, self.m.effects, self.room.level_key(), self.point, self.board_drink).hash(&mut k);
        let key = k.finish();
        self.look.since += self.real;
        self.look.shown += self.real;
        let c = self.base;
        let moved = self.look.cam.is_none_or(|o| !(self.drunk_on && !crate::phone::saving()) && ((o.pos - c.pos).length() > 0.01 || (o.yaw - c.yaw).abs() + (o.pitch - c.pitch).abs() + (o.roll - c.roll).abs() + (o.fov - c.fov).abs() > 0.005));
        let busy = [&self.fov, &self.vig, &self.drunk, &self.dark, &self.board, &self.board_turn, &self.board_back, &self.shelf, &self.tilt, &self.focus, &self.tip, &self.blur3, &self.ghost.1].iter().any(|t| t.busy()) || self.score.iter().any(|t| t.busy())
            || self.eye.busy() || self.off.busy() || self.rot.busy() || self.shake.0 > 0.0 || self.blur.0 > 0.0 || self.pulse() > 0.0 || self.glasses.iter().any(|g| (g.to - g.x).abs() > 0.05 || g.gone > 0.0 && g.gone < RAISED + 0.15 || g.held > 0.0 && g.held < 0.4 || g.t < 0.3) || self.actors.values().any(|a| a.3 > 0.0);
        // on a phone, an idle room is rendered only when the hostess's video has a new frame, and the frame rate drops when the screen is not touched
        let film = self.fam.as_ref().map(|f| f.borrow().frame_no).unwrap_or(0) + self.fam_flip.as_ref().map(|f| (f.2 * 24.0) as usize).unwrap_or(0) + 100000 * self.lips();
        let turned = film != self.look.film;
        self.look.still = if moved || busy || self.input.p.down || self.input.p.released || !self.seated { 0.0 } else { self.look.still + self.real };
        let lazy = crate::phone::small() || self.m.quality < 2;
        let cool = self.look.heat < 2 && crate::phone::saving();
        let due = self.look.rt.is_none() || key != self.look.key || !self.frozen && (!lazy || moved && self.look.heat < 2 || busy && cool || (turned || busy) && self.look.since > 0.030 || self.look.since > 0.060);
        // the drunk waves and sway only distort the finished image, so they can run at the full frame rate
        let sways = self.drunk_on && !self.frozen && crate::phone::saving() && (cool || self.look.shown > 0.030);
        if !due && !sways { return }
        self.look.shown = 0.0;
        if due {
            self.look.key = key; self.look.since = 0.0; self.look.film = film; self.look.cam = Some(c); self.look.drawn += 1;
            if self.board.v < 0.99 { self.draw_board() }
            self.draw_room();
            if self.m.quality > 0 { self.draw_glow() }
        }
        self.look.bent += 1;
        let to = sheet(&mut self.look.rt, w, h, false, 1, false);
        let d = design();
        set_camera(&Camera2D { zoom: vec2(2.0 / d.w, 2.0 / d.h), target: vec2(d.w / 2.0, d.h / 2.0), render_target: Some(to), ..Default::default() });
        gfx::set_scale(h / d.h);
        self.post(d);
        set_default_camera();
    }
    /// Monitors frame times and temperature, and adapts resolution and frame rate.
    fn mind(&mut self, drew: bool) {
        if self.look.stats {
            let (n, t, worst, d) = self.look.seen;
            self.look.seen = (n + 1, t + self.real, worst.max(self.real), d);
            if t > 2.0 { let (w, h) = self.look_size(); crate::phone::say(&format!("stats {:.0} fps, slowest {:.0} ms, room {:.0} times a second at {w}x{h}, work {:.2} + {:.2} + {:.2} ms, each finished room {:.2} ms, warmth {}, mode {:?} seated {}", n as f32 / t, worst * 1000.0, (self.look.drawn - d) as f32 / t, self.look.cost[0] / n as f32, self.look.cost[1] / n as f32, self.look.cost[2] / n as f32, self.look.cost[3] / self.look.drawn_n.max(1) as f32, self.look.heat, self.mode, self.seated)); self.look.seen = (0, 0.0, 0.0, self.look.drawn); self.look.cost = [0.0; 4]; self.look.drawn_n = 0 }
        }
        let lazy = crate::phone::small() || self.m.quality < 2;
        // the reduced idle frame rate is intentional and must not count as slowness
        let rested = self.look.pace.calm;
        self.look.pace.calm = lazy && self.look.still > if self.look.heat >= 2 || !crate::phone::saving() { 2.5 } else { 45.0 };
        self.look.pace.set(if self.look.heat >= 3 { 30 } else { self.m.rate });
        if self.t >= self.look.heat_at { self.look.heat_at = self.t + 5.0; self.look.heat = crate::phone::heat(); }
        if self.m.lines > 0 || !crate::phone::small() && self.m.quality == 2 { self.look.step = 0; return }
        let want = 1.0 / match self.m.rate { _ if rested || self.look.pace.calm => 30.0, 30 => 30.0, _ => 60.0 };
        let l = &mut self.look;
        if drew { l.slow = (l.slow + if self.real > want * 1.35 { self.real } else { -self.real * 1.5 }).max(0.0) }
        let least = match l.heat { 0 | 1 => 0, 2 => 1, _ => 2 };
        if l.step < least { l.step = least; l.calm = 0.0 }
        if l.slow > 1.5 { l.slow = 0.0; l.calm = 0.0; if l.step + 1 < STEPS.len() { l.step += 1; l.wait *= 2.0 } }
        l.calm = if l.heat == 0 && l.slow == 0.0 { l.calm + self.real } else { 0.0 };
        if l.calm > l.wait && l.step > least { l.step -= 1; l.calm = 0.0 }
    }
    /// A small blurred copy of the image, used for bloom.
    fn draw_glow(&mut self) {
        let Some(rt) = &self.rt else { return };
        let head = "#version 100
precision highp float; varying highp vec2 uv; varying lowp vec4 color; uniform sampler2D Texture; uniform vec4 A;
";
        let one = "void main(){ vec3 s = vec3(0.0); for (int i = 0; i < 16; i++) { vec2 o = vec2(mod(float(i), 4.0), floor(float(i) / 4.0)) - 1.5; vec3 c = texture2D(Texture, uv + o * A.xy).rgb; s += c * c; } gl_FragColor = vec4(sqrt(s / 16.0), 1.0); }";
        let two = "void main(){ vec3 g = vec3(0.0); for (int i = 0; i < 8; i++) { float k = float(i) * 0.7854; vec2 o = vec2(cos(k), sin(k) * 1.78); g += max(texture2D(Texture, uv + o * 0.004).rgb - 0.55, 0.0) + max(texture2D(Texture, uv + o * 0.011).rgb - 0.55, 0.0); } gl_FragColor = vec4(g / 8.0, 1.0); }";
        let soft = sheet(&mut self.look.soft, 480.0, 270.0, false, 1, false);
        if let Some(m) = gfx::effect("glow1", &format!("{head}{one}"), &[("A", UniformType::Float4)], &[]) { m.set_uniform("A", vec4(1.0 / 960.0, 1.0 / 540.0, 0.0, 0.0)); through(&rt.texture, &soft, &m) }
        if let Some(m) = gfx::effect("glow2", &format!("{head}{two}"), &[("A", UniformType::Float4)], &[]) { through(&soft.texture, &self.glow, &m) }
    }
    fn post(&mut self, d: Rect) {
        let Some(rt) = &self.rt else { return };
        // A: vignette, drunk, blur, time  C: dark, negative, focus, look  D: view size, outline, smoke
        let src = "
precision highp float; varying highp vec2 uv; varying lowp vec4 color; uniform sampler2D Texture; uniform sampler2D Edge; uniform sampler2D Glow; uniform sampler2D Line; uniform sampler2D Halo; uniform sampler2D Lut; uniform sampler2D LutF; uniform sampler2D Smoke; uniform sampler2D Blobs; uniform sampler2D Grain;
uniform vec4 A; uniform vec4 C; uniform vec4 W; uniform vec4 N; uniform vec4 D; uniform vec4 S; uniform vec4 T; uniform vec4 K; uniform vec4 H0; uniform vec4 H1; uniform vec4 H2;
#ifdef WARP
vec2 at(vec2 p){ vec3 q = vec3(p * 2.0 - 1.0, 1.0); return vec2(dot(H0.xyz, q), dot(H1.xyz, q)) / dot(H2.xyz, q) * 0.5 + 0.5; }
#else
#define at(p) (p)
#endif
vec3 grade(sampler2D t, vec3 c){ c = clamp(c, 0.0, 1.0) * 63.0; float b = floor(c.b); vec2 q = (c.rg + 0.5) / 512.0; vec2 a0 = vec2(mod(b, 8.0), floor(b / 8.0)) / 8.0; float b1 = min(b + 1.0, 63.0); vec2 a1 = vec2(mod(b1, 8.0), floor(b1 / 8.0)) / 8.0; return mix(texture2D(t, a0 + q).rgb, texture2D(t, a1 + q).rgb, c.b - b); }
float deep(vec2 p){ vec4 e = texture2D(Edge, p); return (e.b + e.a / 255.0) * 4000.0; }
vec3 lay(vec3 a, vec3 b){ return mix(2.0 * a * b, 1.0 - 2.0 * (1.0 - a) * (1.0 - b), step(0.5, a)); }
/// depth of field: the background is blurred with distance; the hostess and the objects in front of her stay sharp
vec3 seen(vec2 p, float z){
 vec4 c = texture2D(Texture, p);
#ifndef FAR
 return c.rgb;
#else
 float r = C.z * clamp((z - K.y - 20.0) / 90.0, 0.0, 1.0) * (1.0 - c.a);
 if (r < 0.05) return c.rgb;
 vec3 s = c.rgb; float n = 1.0;
 for (int i = 0; i < FAR; i++) { float k = float(i) * 2.39996; vec2 o = vec2(cos(k), sin(k)) * sqrt((float(i) + 0.5) / float(FAR)) * r * 0.0135 * D.y / D.xy; vec4 q = texture2D(Texture, p + o); float w = 1.0 - q.a; s += q.rgb * w; n += w; }
 return s / n;
#endif
}
float ink(vec2 p, float z){
 vec2 o = 0.9 * D.y / 1080.0 / D.xy; float e = 0.0; vec2 n0 = texture2D(Edge, p).rg;
 for (int i = 0; i < 4; i++) { vec2 q = i == 0 ? vec2(o.x, o.y) : i == 1 ? vec2(-o.x, o.y) : i == 2 ? vec2(o.x, -o.y) : vec2(-o.x, -o.y); float w = deep(p + q); e = max(e, step(min(30.0, 6.0 + z * 0.03), w - z)); e = max(e, 0.75 * smoothstep(0.22, 0.32, length(texture2D(Edge, p + q).rg - n0)) * step(abs(w - z), 30.0)); }
 return e * smoothstep(2600.0, 1400.0, z);
}
vec3 whole(vec2 p){ float t = A.w;
 vec2 s = vec2(p.x, 1.0 - p.y); p = at(p);
 float z = deep(p); float m = texture2D(Texture, p).a;
 vec3 c = seen(p, z);
#ifdef WARP
 if (A.z > 0.01) { vec3 x = c; for (int i = 1; i < 9; i++) x += texture2D(Texture, mix(p, vec2(0.5), float(i) * 0.022 * A.z)).rgb; c = x / 9.0; }
#endif
 c *= 1.0 - ink(p, z) * (1.0 - m) * D.z * (1.0 - 0.8 * C.z * clamp((z - K.y - 20.0) / 90.0, 0.0, 1.0));
#ifdef GLOW
 c += texture2D(Glow, p).rgb * 0.275 * (1.0 - m);
#endif
#ifdef HOT
 vec3 li = texture2D(Line, p).rgb * (1.0 - m), ha = texture2D(Halo, p).rgb * (1.0 - m);
 c += ha * 0.9; c = mix(c, vec3(1.0) * max(li.r, max(li.g, li.b)) + li, smoothstep(0.12, 0.7, max(li.r, max(li.g, li.b))));
#endif
#if LOOK > 1
 {
  vec3 f = c;
  vec3 b = grade(Lut, clamp(c * K.x, 0.0, 1.0));
#if LOOK > 3
   vec4 l = texture2D(Blobs, s);
   if (S.w > 0.5) {
    vec2 cell = vec2(96.0, 54.0); vec2 k = floor(s * cell); vec2 h = (k + 0.5) / cell; vec2 r = fract(s * cell);
    float w = smoothstep(1.0 - 0.25, 1.0 + 0.25, length((s - vec2(0.5156, 0.5111)) / vec2(0.3229, 0.4444)));
    if (s.x > S.x && s.x < S.x + S.z && s.y > S.y - 0.34 && s.y < S.y + 0.36) w = 0.0;
    vec2 u = vec2(h.x, 1.0 - h.y); vec4 q = texture2D(Texture, at(u));
    vec3 e = grade(Lut, clamp(q.rgb * K.x, 0.0, 1.0));
    vec2 b0 = vec2(h.x + (r.x < 0.5 ? -1.0 : 1.0) / cell.x, u.y); vec2 b1 = vec2(u.x, u.y - (r.y < 0.5 ? -1.0 : 1.0) / cell.y);
    float L = dot(e, vec3(0.33)); 
    float dl = max(L - dot(texture2D(Texture, at(b0)).rgb, vec3(0.33)), 0.0) * step(min(r.x, 1.0 - r.x), 0.055) + max(L - dot(texture2D(Texture, at(b1)).rgb, vec3(0.33)), 0.0) * step(min(r.y, 1.0 - r.y), 0.055);
    float line = step(min(min(r.x, 1.0 - r.x), min(r.y, 1.0 - r.y)), 0.055);
    vec3 tile = mix(b, e, 0.62); tile = tile * (1.0 + line * 0.10) + dl * 0.22; b = mix(b, tile, w * (1.0 - m));
   }
   { vec3 k = clamp(lay(b, clamp((l.rgb - 0.5) * 1.35 + 0.5, 0.0, 1.0)), 0.0, 1.0); b = mix(b, k, T.w * (1.0 - 0.72 * K.z) * smoothstep(1.15, 0.75, dot(b, vec3(0.33)) )); }
   f = mix(grade(LutF, clamp(c * 1.06, 0.0, 1.0)), c * vec3(1.12, 0.96, 1.12), 0.9);
#elif LOOK > 2
  { b = mix(b, lay(b, vec3(0.953, 0.141, 0.326)), 0.318); f = mix(c, grade(LutF, c * 1.05), 0.6); }
#else
  { f = mix(c, grade(LutF, c), 0.6); vec3 sc = b * vec3(1.138, 0.522, 0.732) + vec3(0.0864, -0.0536, -0.053); b = mix(b, max(sc, 0.0), 0.149); b += (texture2D(Grain, s * D.xy / 1024.0 + fract(t * 7.3)).r - 0.7) * 0.06; }
#endif
  c = mix(b, f, m);
  if (D.w > 0.0) { vec2 o = vec2(sin(t * 0.07 * 6.28 + s.y * 4.0), cos(t * 0.0881 * 6.28 + s.x * 5.0)) * 0.03; float k = texture2D(Smoke, s * 0.94 + 0.03 + o).r; c += k * T.rgb * D.w * (1.0 - m * 0.6); }
 }
#endif
 return c; }
void main(){ vec2 p = uv; float t = A.w;
 vec2 q = (uv - 0.5) * vec2(1.25, 1.0); float v = (1.0 - smoothstep(0.35, 0.95, length(q)) * A.x) * (1.0 - C.x);
#ifdef WARP
 // drunk: distort the edges of the image, keep the centre clear
 float rim = W.x > 0.0 ? max(smoothstep(0.80, 1.20, length(uv * 2.0 - 1.0)), W.z) : 0.0;
 if (rim > 0.0) { vec2 f = uv * vec2(3.2, 1.8) + W.w; vec2 g = uv * vec2(5.9, 3.3) - W.w * 1.7;
  p += vec2(sin(f.y * 6.3 + 1.7 * sin(f.x * 3.1)) + 0.6 * sin(g.y * 7.9 + g.x * 2.3), cos(f.x * 5.1 + 1.3 * sin(f.y * 4.3)) + 0.6 * cos(g.x * 6.7 - g.y * 3.7)) * vec2(0.5625, 1.0) * W.x * rim * 0.30; p = clamp(p, 0.001, 0.999); }
 v *= mix(1.0, W.y, rim) * (1.0 - C.y * rim);
#endif
#ifdef PULSE
 // strong drink: slight zoom, red/blue channel offset, light veil
 vec2 o = (p - 0.5) * (1.0 - 0.06 * N.z);
 vec3 c = vec3(whole(0.5 + o * (1.0 + N.y)).r, whole(0.5 + o).g, whole(0.5 + o * (1.0 - N.y)).b);
 c = clamp((c * v - 0.012 * N.w) * (1.0 + 0.19 * N.w), 0.0, 1.0);
 vec3 n = clamp((0.5 - c) * 1.677 + 0.5, 0.0, 1.0) * vec3(0.946, 0.869, 0.898);
 vec3 l = pow(c, vec3(2.2)), m = pow(n, vec3(2.2));
 // the veil is added as light, so bright areas stay bright; over the limit the image becomes its negative
 c = pow(K.w > 0.5 ? mix(l, m, N.x) : l + (1.0 - l) * m * N.x, vec3(0.4545));
#else
 vec3 c = whole(p) * v;
#endif
 gl_FragColor = vec4(c, 1.0) * color; }";
        let f4 = |n: &'static str| (n, UniformType::Float4);
        let look = self.look();
        let far = if self.focus.v > 0.01 && self.m.effects { [6, 10, 14][self.m.quality.clamp(0, 2) as usize] } else { 0 };
        let pulse = self.nega.1 > 0.0 && self.nega.0 > PULSE[0];
        let warp = self.drunk_on || self.blur.0 > 0.0 && self.blur.1 > 0.0;
        let (hot, glow) = (!self.room.hot.is_empty(), self.m.quality > 0);
        let make = |far: i32, warp: bool, pulse: bool| {
            let mut head = format!("#version 100\n#define LOOK {look}\n");
            if far > 0 { head += &format!("#define FAR {far}\n") }
            for (on, n) in [(warp, "WARP"), (pulse, "PULSE"), (hot, "HOT"), (glow, "GLOW")] { if on { head += &format!("#define {n}\n") } }
            gfx::effect(&format!("post{look}-{far}-{warp}-{pulse}-{hot}-{glow}"), &(head + src), &[f4("A"), f4("C"), f4("D"), f4("S"), f4("T"), f4("K"), f4("W"), f4("N"), f4("H0"), f4("H1"), f4("H2")], &["Edge", "Glow", "Line", "Halo", "Lut", "LutF", "Smoke", "Blobs", "Grain"])
        };
        // compile the shaders while the screen is black, to avoid a stutter at the first strong drink
        if self.seated && self.m.effects && self.black.v > 0.95 { let f = [6, 10, 14][self.m.quality.clamp(0, 2) as usize]; make(f, true, false); make(f / 2, true, true); }
        if let Some(m) = make(if pulse { far / 2 } else { far }, warp, pulse) {
            let walk = !self.seated;
            let n = look.clamp(2, 4);
            let bend = self.cam.onto(&self.base, d.w / d.h);
            for (n, v) in ["H0", "H1", "H2"].iter().zip(bend) { m.set_uniform(n, v) }
            m.set_uniform("A", vec4(self.vig.v, 0.0, if self.blur.1 > 0.0 { (self.blur.0 / self.blur.1).min(1.0) * 0.8 } else { 0.0 }, self.t as f32 % 1000.0));
            m.set_uniform("C", vec4(self.dark.v.clamp(0.0, 1.0), if self.drunk_on { 0.5 * self.drunk.v.clamp(0.0, 1.0) } else { 0.0 }, self.focus.v * if self.m.effects { 1.0 } else { 0.0 }, look as f32));
            m.set_uniform("D", vec4(rt.texture.width(), rt.texture.height(), 1.0, match (look, walk) { (2, _) => 0.2824, (3, _) => 0.2824, (4, true) => 0.2824, _ => 0.0 }));
            // no block artefacts over the score board
            let at = |x: f32| self.cam.project(vec3(x, -170.0, 170.0), d.w / d.h).unwrap_or(vec2(2.0, 0.5));
            let (a, b) = (at(37.0), at(103.0));
            m.set_uniform("S", vec4(a.x, a.y, b.x - a.x, if look == 4 && !walk { 1.0 } else { 0.0 }));
            let k = |i: usize, d: f32| self.tune.get(i).copied().unwrap_or(d);
            m.set_uniform("T", match look { 4 => vec4(2.2, 0.35, 1.9, k(2, 0.95)), _ => vec4(2.7834, 0.1574, 0.6609, 0.0) });
            m.set_uniform("K", vec4(if look == 4 { 1.1 } else { 1.0 }, (self.cam.pos - vec3(0.0, -200.0, self.cam.pos.z)).length(), if walk { 0.0 } else { 1.0 }, if self.nega.1 >= 1.0 { 1.0 } else { 0.0 }));
            // drunk: wave strength, brightness, whole image instead of the edges, speed; interpolated between two levels
            let lv = self.drunk.v.clamp(0.0, 4.0); let (i, f) = (lv as usize, lv.fract());
            let glide = |v: [f32; 5]| v[i] + (v[(i + 1).min(4)] - v[i]) * f;
            m.set_uniform("W", if self.drunk_on { vec4(glide([0.03, 0.08, 0.12, 0.01, 0.12]), glide([1.12, 1.18, 1.27, 1.27, 1.27]), glide([0.0, 0.0, 0.0, 1.0, 1.0]), self.drift) } else { Vec4::ZERO });
            let (sp, zoom) = self.split();
            m.set_uniform("N", vec4(self.pulse() * self.nega.1, 0.047 * sp, zoom, sp));
            if let Some(e) = &self.edge { m.set_texture("Edge", e.texture.clone()) }
            m.set_texture("Glow", self.glow.texture.clone());
            for (n, t) in [("Line", &self.look.line), ("Halo", &self.look.halo)] { if let Some(t) = t { m.set_texture(n, t.texture.clone()) } }
            for (a, b) in [("Lut", format!("T_LevelLook_LUT_L{n}_BG")), ("LutF", format!("T_LevelLook_LUT_L{n}_Fam")), ("Smoke", "T_LevelLook_Smoke_L2".into()), ("Blobs", "T_LevelLook_Blobs_L4".into()), ("Grain", "T_LevelLook_Grain".into())] { if let Some(t) = gfx::tex(&b) { m.set_texture(a, t) } }
            gl_use_material(&m);
            draw_texture_ex(&rt.texture, d.x, d.y, WHITE, DrawTextureParams { dest_size: Some(vec2(d.w, d.h)), flip_y: true, ..Default::default() });
            gl_use_default_material();
        }
        for f in &self.flies { if let Some(p) = self.cam.project(f.0, d.w / d.h) { let a = (f.2 * 2.0).min(1.0) * (3.0 - f.2).clamp(0.0, 1.0); draw_circle(p.x * d.w, p.y * d.h, 11.0, Color::new(1.0, 0.75, 0.25, 0.14 * a)); draw_circle(p.x * d.w, p.y * d.h, 4.0, Color::new(1.0, 0.92, 0.6, 0.9 * a)) } }
    }
    /// Mouth opening of the hostess: 0 = closed, 1 and 2 = open.
    fn lips(&self) -> usize { if self.mouth < 0.03 || self.talk.soul || self.black.v > 0.9 || !self.seated || self.fam_flip.is_some() { 0 } else if self.mouth > 0.16 { 2 } else { 1 } }
    /// Lip movement: the game's open-mouth images are drawn over her video while she speaks, behind the objects in front of her.
    fn mouth_card(&self) -> Option<Extra> {
        let wide = self.lips();
        if wide == 0 { return None }
        let v = self.room.fam.as_ref()?.borrow();
        v.tex?;
        let c = self.db["assets"]["DA_FamMouthTable"]["Clips"].as_array().and_then(|a| a.iter().find(|c| c["MediaSourcePath"].as_str() == Some(v.name.as_str())))?;
        let o = if wide == 2 { &c["LargeOpen"] } else { &c["SmallOpen"] };
        let tx = o["Texture"].as_str()?;
        let g = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
        let (sw, sh) = (g(&c["SourceImageSize"]["X"]).max(1.0), g(&c["SourceImageSize"]["Y"]).max(1.0));
        let n = c["FrameCount"].as_u64().unwrap_or(1).max(1) as usize;
        let fy = o["FrameOffsetY"][v.frame_no % n].as_f64().map(|y| y as f32 - g(&o["ImagePosition"]["Y"])).unwrap_or(0.0);
        let pl = self.room.items.iter().find(|i| i.name == "PlaneMovie")?;
        let (x, y, w, h) = (g(&o["TexturePosition"]["X"]), g(&o["TexturePosition"]["Y"]) + fy, g(&o["TextureSize"]["X"]), g(&o["TextureSize"]["Y"]));
        let at = pl.m.transform_point3(vec3(((x + w / 2.0) / sw - 0.5) * 100.0, ((y + h / 2.0) / sh - 0.5) * 100.0, 0.0));
        let at = at + (self.cam.pos - at).normalize_or_zero() * 0.4;
        let m = Mat4::from_cols(pl.m * vec4(w / sw * 100.0, 0.0, 0.0, 0.0), vec4(0.0, 1.0, 0.0, 0.0), pl.m * vec4(0.0, -h / sh * 100.0, 0.0, 0.0), at.extend(1.0));
        Some(Extra { m, what: What::Tex(tx.into()), tint: self.room.fam_tint.extend(1.0).into(), order: 0.5 })
    }
    fn draw_hands(&mut self, d: Rect) {
        if !self.hands.on { return }
        let n = self.hands.anim.clone();
        let l = self.layer(&n, (self.hands.from as usize).min(self.hands.max.max(1) - 1));
        let Some((t, q)) = gfx::tex_at(&l) else { return };
        let r = gfx::cover(1920.0, 1080.0, d);
        let fade = if n.ends_with("WaitCheer") { (self.hands.from / 5.0).min(1.0) } else { 1.0 };
        let off = if n.ends_with("Player_Drink") { self.tune.get(5).copied().unwrap_or(350.0) / 1920.0 } else { 0.0 };
        let (w, h, y) = (r.w * q[2], r.h * q[3], r.y + r.h * q[1]);
        // the left hand is the right one mirrored; with two hands, the left one is already fully visible
        if self.hands.sides > 0 { draw_texture_ex(&t, r.x + r.w * (1.0 - q[0] - q[2] - off), y, Color::new(1.0, 1.0, 1.0, if self.hands.sides == 2 { 1.0 } else { fade }), DrawTextureParams { dest_size: Some(vec2(w, h)), flip_x: true, ..Default::default() }) }
        if self.hands.sides != 1 { gfx::img(&t, Rect::new(r.x + r.w * (q[0] + off), y, w, h), Color::new(1.0, 1.0, 1.0, fade)) }
    }
    /// Image name of one frame of a hand animation.
    pub fn layer(&self, anim: &str, frame: usize) -> String {
        thread_local! { static M: RefCell<HashMap<String, Vec<usize>>> = RefCell::new(HashMap::new()); }
        let k = M.with(|m| { let mut m = m.borrow_mut(); let v = m.entry(anim.into()).or_insert_with(|| crate::fs::json(&format!("tex/{anim}.frames.json"))["FrameToSlice"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as usize).collect()).unwrap_or_default()); if v.is_empty() { 0 } else { v[frame.min(v.len() - 1)] } });
        format!("{anim}#{k}")
    }
    /// Preloads the first frame of every hand animation used in a duel.
    pub fn preload_hands(&self) {
        for n in ["T2DArray_Choise_Wait", "T2DArray_Choise_Yes", "T2DArray_Choise_No", "T2DArray_Player_WaitCheer", "T2DArray_Player_Cheer", "T2DArray_Player_Drink", "T2DA_Number"] { gfx::preload(&format!("{n}#0")) }
        for n in ["Tavern_GUI_01_DaialogueBASE-01_DialogueBox", "T_KNACKEFFECT_FIRE_A_0001", "T_GLASS_A_TYPEA_LOOP_0001", "T_GLASS_A_TYPEA_SELECT_0001", "T_FIRE_A_TYPEA_LOOP_0001", "T_MainGame_RunSkillFrame", "T_CARD_I_99_Background", "Base_Button_Normal_", "T_LevelLook_Grain", "Tavern_GUI_03_FamLINE_fam_serif_shadow"] { gfx::preload(n) }
        for w in 1..3 { for k in 0..2 { for hot in [false, true] { gfx::preload(&crate::duel::ribbon(w, k, hot)) } } }
    }
    fn draw_comic(&mut self, d: Rect) {
        if !self.comic.on { return }
        draw_rectangle(d.x, d.y, d.w, d.h, BLACK);
        let s = stage();
        let k = s.w / 1920.0;
        let area = Rect::new(s.x + 150.0 * k, s.y + 150.0 * k, s.w - 300.0 * k, s.h - 300.0 * k);
        let c = &self.comic;
        let zoom = c.zoom.v;
        let place = |w: f32, h: f32| { let mut r = gfx::cover(w, h, area); if !c.full { r = gfx::contain(w, h, Rect::new(s.x + 160.0 * k, s.y + 290.0 * k, 1600.0 * k, 600.0 * k)) } let m = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0) + c.off.v * k * 4.0; Rect::new(m.x - r.w * zoom / 2.0, m.y - r.h * zoom / 2.0, r.w * zoom, r.h * zoom) };
        if !c.backdrop.is_empty() { if let Some(t) = gfx::tex(&c.backdrop) { gfx::img(&t, gfx::cover(t.width(), t.height(), area), WHITE) } }
        if c.img.starts_with("MT_") { if let Some(f) = &c.film { let f = f.borrow(); if f.ready() { let r = gfx::cover(f.w as f32, f.h as f32, area); gfx::film(&f, r, c.key, WHITE) } } }
        else if let Some(t) = gfx::tex(&c.img) { gfx::img(&t, place(t.width(), t.height()), WHITE) }
        for (n, p, h, t) in &c.flips { self.flip2d(n, self.room.frame_of(n, self.t as f32, true), vec2(s.x + s.w * p.x / 100.0, s.y + s.h * p.y / 100.0), h * k, *t) }
        for (n, p, h, a, t0) in &c.glow { if let Some(t) = gfx::tex(n) { let hh = s.h * h / 100.0; let ww = hh * t.width() / t.height(); let al = ((self.t as f32 - t0) * 1.6).clamp(0.0, 1.0); let pu = 0.8 + 0.2 * (self.t as f32 * 2.6).sin(); draw_texture_ex(&t, s.x + s.w * p.x / 100.0 - ww * 0.56, s.y + s.h * p.y / 100.0 - hh * 0.56, Color::new(1.0, 0.85, 0.5, 0.3 * al * pu), DrawTextureParams { dest_size: Some(vec2(ww * 1.12, hh * 1.12)), rotation: a.to_radians(), ..Default::default() }); draw_texture_ex(&t, s.x + s.w * p.x / 100.0 - ww / 2.0, s.y + s.h * p.y / 100.0 - hh / 2.0, Color::new(1.0, 1.0, 1.0, al), DrawTextureParams { dest_size: Some(vec2(ww, hh)), rotation: a.to_radians(), ..Default::default() }) } }
        let c = &self.comic;
        if c.black.v > 0.0 { draw_rectangle(d.x, d.y, d.w, d.h, Color::new(0.0, 0.0, 0.0, c.black.v)) }
        // black bars outside the image
        for r in [Rect::new(d.x, d.y, area.x - d.x, d.h), Rect::new(area.x + area.w, d.y, d.w, d.h), Rect::new(d.x, d.y, d.w, area.y - d.y), Rect::new(d.x, area.y + area.h, d.w, d.h)] { draw_rectangle(r.x, r.y, r.w, r.h, BLACK) }
        if let Some(t) = gfx::tex("T_MainGame_RunSkillFrame") { gfx::img(&t, s, WHITE) }
    }
    /// Draws one flipbook frame; `k` = screen units per sheet unit, `at` = centre of the sheet. All frames share one scale.
    pub fn flip_whole(&self, flip: &str, frame: usize, at: Vec2, k: f32, a: f32) {
        let Some((t, r, uv)) = self.room.sprite(&self.room.flip_sprite(flip, frame)) else { return };
        let Some(t) = gfx::tex(&t) else { return };
        let (tw, th) = (t.width(), t.height());
        gfx::img_part(&t, Rect::new(at.x + r[0] * k, at.y - r[1] * k, (r[2] - r[0]) * k, (r[1] - r[3]) * k), Rect::new(uv[0] * tw, uv[1] * th, (uv[2] - uv[0]) * tw, (uv[3] - uv[1]) * th), Color::new(1.0, 1.0, 1.0, a));
    }
    /// Same, with `at` as the common centre of all frames and `h` as the height of the tallest one.
    pub fn flip2d(&self, flip: &str, frame: usize, at: Vec2, h: f32, a: f32) {
        let b = self.room.flip_box(flip);
        let k = h / (b[1] - b[3]).max(1.0);
        self.flip_whole(flip, frame, at + vec2(-(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0) * k, k, a);
    }
    /// Displayed frames per second, updated twice a second.
    fn draw_counter(&mut self, d: Rect) {
        let c = &mut self.look.count;
        c.0 += 1; c.1 += self.look.raw;
        if c.1 >= 0.5 { c.2 = (c.0 as f32 / c.1).round() as i32; c.0 = 0; c.1 = 0.0 }
        if !self.m.fps || c.2 == 0 { return }
        let s = format!("{} FPS", c.2);
        let col = if c.2 >= 50 { Color::new(0.25, 1.0, 0.55, 0.95) } else if c.2 >= 28 { Color::new(1.0, 0.85, 0.3, 0.95) } else { Color::new(1.0, 0.35, 0.35, 0.95) };
        let w = gfx::width(&s, Face::Main, 30.0);
        gfx::text(&s, d.w - w - 74.0, 12.0, Face::Main, 30.0, col, Some((4.0, Color::new(0.0, 0.0, 0.0, 0.9))));
    }
    /// The words above the glasses that stand for an answer.
    fn draw_labels(&mut self, d: Rect) {
        if self.black.v >= 1.0 { return }
        for g in &self.glasses {
            if g.label.is_empty() || g.gone > 0.0 || g.label.parse::<i32>().is_ok() { continue }
            let at = |x: f32, z: f32| self.cam.project(vec3(x, -139.0, z), d.w / d.h).map(|p| vec2(p.x * d.w, p.y * d.h));
            let (Some(c), Some(l), Some(r)) = (at(g.x, 146.6), at(g.x - 24.36, 146.6), at(g.x + 24.36, 146.6)) else { continue };
            // the label is a sheet of 480 x 240 points, 50.4 cm wide, whose text shrinks to fit
            let (s, k) = (ui::tr(&g.label), (r.x - l.x) / 464.0);
            let full = 80.0 * 4.0 / 3.0 * k;
            let px = full * (464.0 * k / gfx::width(&s, Face::Main, full).max(1.0)).min(1.0);
            let a = (g.t * 5.0).min(1.0) * (1.0 - self.black.v);
            let col = Color::new(1.0, 0.96, 0.86, a);
            gfx::text(&s, c.x - gfx::width(&s, Face::Main, px) / 2.0, c.y - px * 0.6, Face::Main, px, col, Some((6.0 * k, Color::new(0.05, 0.02, 0.02, a))));
        }
    }
    fn draw_talk(&mut self, d: Rect) {
        let t = &self.talk;
        if t.fade <= 0.0 || t.lines.is_empty() { return }
        let s = stage();
        let y = if let Some(p) = self.comic.pos.filter(|_| self.comic.on) { s.y + s.h * p.y / 100.0 } else if self.comic.on { s.y + 225.0 } else if t.soul { 87.0 } else { 130.0 };
        let a = t.fade;
        if let Some(x) = gfx::tex("Tavern_GUI_03_FamLINE_fam_serif_shadow") { gfx::img(&x, if self.comic.on { Rect::new(s.x, s.y + 145.6, s.w, 160.0) } else { Rect::new(d.x, 0.0, d.w, 160.0) }, Color::new(0.0, 0.0, 0.0, a)) }
        let px = 32.0;
        let lh = 44.0;
        let maxw = s.w - 420.0;
        let mut rows = vec![];
        for l in &t.lines { rows.extend(gfx::wrap(l, Face::Main, px, maxw)) }
        let y0 = y - lh * rows.len() as f32 / 2.0;
        let mut left = t.shown as usize;
        let col = Color::new(1.0, 1.0, 1.0, a);
        let wide = rows.iter().map(|l| gfx::width(l, Face::Main, px)).fold(0.0, f32::max);
        let mut end = Vec2::ZERO;
        for (i, l) in rows.iter().enumerate() {
            let w = gfx::width(l, Face::Main, px);
            let n = l.chars().count();
            let cut: String = l.chars().take(left).collect();
            // souls speak in one text block, everyone else line by line, centred
            let x = if t.soul { d.x + (d.w - wide - 38.0) / 2.0 } else { d.x + (d.w - w) / 2.0 };
            let y = y0 + i as f32 * lh;
            gfx::slanted(0.15, y + lh / 2.0, || gfx::text(&cut, x, y, Face::Main, px, col, Some((4.0, Color::new(0.0, 0.0, 0.0, 0.9 * a)))));
            end = vec2(x + w + 26.0, y + lh / 2.0);
            left = left.saturating_sub(n);
        }
        if !t.auto && self.talk_done() { if let Some(x) = gfx::tex("fam_serif_Wait_icon") { let b = (self.t as f32 * 4.0).sin() * 5.0; draw_texture_ex(&x, end.x - 19.0, end.y - 9.0 + b, Color::new(1.0, 1.0, 1.0, a), DrawTextureParams { dest_size: Some(vec2(38.0, 18.0)), rotation: std::f32::consts::PI, ..Default::default() }) } }
    }
    fn draw_hud(&mut self, d: Rect) {
        if self.comic.on || self.ending.is_some() { return }
        let (lv, rd, turn, c) = (self.s.level, self.s.round, self.s.turn, self.coin_shown.round() as i32);
        let rules = self.s.rules.clone();
        let names: Vec<String> = rules.iter().map(|r| ui::tr(self.asset(&format!("DA_FamSkillItem_{r:04}"))["ItemName"].as_str().unwrap_or(""))).collect();
        let t = &mut self.hud_tree;
        t.n("WB_Coin").show(self.coin_ui);
        t.n("WB_Coin").rt[1] = if self.seated { 0.0 } else { -125.5 };
        t.text("WB_Coin/Money_text", &c.to_string());
        let nt = self.coin_note;
        t.n("Money_text_ChangeValue").show(nt.1 > 0.0 && nt.0 != 0);
        t.text("Money_text_ChangeValue", &format!("{}{}", if nt.0 > 0 { "+" } else { "" }, nt.0));
        t.n("Money_text_ChangeValue").col = Some(if nt.0 >= 0 { [0.1, 1.0, 0.35, 1.0] } else { [1.0, 0.05, 0.15, 1.0] });
        t.n("RoundTurnCount").show(self.hud);
        t.text("TextBlock_Level", &ui::trf("#SYS_05BTN_TURN_000", &lv.to_string()));
        t.text("TextBlock_Round", &ui::trf("#SYS_05BTN_TURN_010", &rd.to_string()));
        t.text("TextBlock_Turn", &format!("{}  {turn}", ui::tr("#SYS_05BTN_TURN_020"))); t.n("TextBlock_Turn_Count").show(false);
        t.n("Overlay_Turn").rt[1] = 32.0;
        t.n("CurrentFamRule").show(self.hud && !names.is_empty());
        let inward = if std::mem::take(&mut self.framed) { 158.0 } else { 0.0 };
        for (n, k) in [("WB_Coin", 1.0), ("CurrentFamRule", 1.0), ("RoundTurnCount", -1.0)] { t.n(n).rt[0] = inward * k }
        if let Some(n) = names.first() { t.text("CurrentFamRule/TextBlock_SkillName", n) }
        t.n("CurrentFamRule/Overlay_Name2").show(names.len() > 1);
        if let Some(n) = names.get(1) { t.text("CurrentFamRule/TextBlock_SkillName2", n) }
        t.n("GameMenuOpenButton").show(self.hud || self.control);
        t.n("StatusCheckButton").show(false);
        t.n("SelectGlassGuide").show(false);
        let p = if self.input.p.hover || self.input.p.down || self.input.p.released { self.input.p } else { Pointer { pos: vec2(-9.0, -9.0), ..self.input.p } };
        t.draw(d, p);
    }
    fn draw_belt(&mut self, d: Rect) {
        if self.belt.1 > 0.0 {
            let a = (self.belt.1 * 3.0).min(1.0) * ((2.6 - self.belt.1) * 4.0).clamp(0.0, 1.0);
            if let Some(t) = gfx::tex("Tavern_GUI_28_MessageObi") { let c = gfx::cover(1920.0, 1080.0, d); gfx::img(&t, c, Color::new(1.0, 1.0, 1.0, a)) }
            let s = ui::tr(&self.belt.0);
            let px = 48.0;
            let rows = gfx::wrap(&s, Face::Main, px, d.w - 500.0);
            let (lh, _) = gfx::metrics(Face::Main, px);
            for (i, l) in rows.iter().enumerate() { let w = gfx::width(l, Face::Main, px); gfx::text(l, (d.w - w) / 2.0, d.h / 2.0 - lh * rows.len() as f32 / 2.0 + i as f32 * lh, Face::Main, px, Color::new(1.0, 1.0, 1.0, a), None) }
        }
        if !self.guide.is_empty() { let s = ui::tr(&self.guide); let px = 34.0; let w = gfx::width(&s, Face::Main, px); if let Some(t) = gfx::tex("daialgue_0316") { gfx::img(&t, Rect::new((d.w - w) / 2.0 - 60.0, d.h - 230.0, w + 120.0, 74.0), WHITE) } gfx::text(&s, (d.w - w) / 2.0, d.h - 217.0, Face::Main, px, WHITE, None) }
        if self.toast > 0.0 { let s = ui::tr("#SYS_AUTOSAVE_000"); let s = if s.is_empty() { "…".to_string() } else { s }; let w = gfx::width(&s, Face::Main, 26.0); gfx::text(&s, d.w - w - 60.0, d.h - 70.0, Face::Main, 26.0, Color::new(0.9, 0.9, 0.9, self.toast.min(1.0)), None) }
        if self.over_bonus > 0.0 { let s = ui::tr("#SYS_05BTN_ING_070"); let px = 92.0; let w = gfx::width(&s, Face::Heading, px); let a = self.over_bonus.min(1.0); gfx::text(&s, (d.w - w) / 2.0, d.h * 0.36, Face::Heading, px, Color::new(1.0, 0.1, 0.4, a), Some((4.0, Color::new(0.0, 0.0, 0.0, a)))) }
    }
    /// Draws one frame of the whole game, with any open windows on top, and waits for the next one.
    pub async fn show(&mut self, trees: &mut [&mut Tree]) {
        let mut over = |g: &mut G, d: Rect| { let p = g.input.p; let n = trees.len(); for (i, t) in trees.iter_mut().enumerate() { t.draw(d, if i + 1 == n { p } else { Pointer { pos: vec2(-9e3, -9e3), ..Default::default() } }) } let _ = d; };
        self.paint(&mut over).await
    }
    pub async fn frame(&mut self) { self.show(&mut []).await }
    pub async fn paint(&mut self, over: &mut dyn FnMut(&mut G, Rect)) {
        { let _l = crate::phone::late("part", "pictures"); gfx::begin_frame(); }
        ui::BUTTONS.with(|b| b.borrow_mut().clear());
        let t0 = std::time::Instant::now();
        { let _l = crate::phone::late("part", "update"); self.update(); }
        let t1 = std::time::Instant::now();
        let d = design();
        // skip the room completely while something else covers it
        let covered = self.black.v >= 0.999 || self.screen.as_ref().is_some_and(|f| f.borrow().ready()) && !self.screen_key;
        let world = !(self.comic.on && !self.comic.black.busy()) && self.mode != Mode::Title && !covered;
        let n = self.look.bent;
        if world { let _l = crate::phone::late("part", "room"); self.refresh() } else { self.look.still = 0.0 }
        if self.look.stats && std::env::var("ASMO_FINISH").is_ok() { unsafe { get_internal_gl().flush(); miniquad::gl::glFinish() } }
        let paper = crate::phone::late("part", "paper");
        let t2 = std::time::Instant::now();
        self.look.drew = self.look.bent != n;
        let v0 = view();
        let k = d.w / v0.w;
        set_default_camera();
        clear_background(BLACK);
        set_camera(&Camera2D { zoom: vec2(2.0 / d.w, 2.0 / d.h), target: vec2(d.w / 2.0, d.h / 2.0), viewport: Some((v0.x as i32, v0.y as i32, v0.w as i32, v0.h as i32)), ..Default::default() });
        gfx::set_scale(1.0 / k);
        if world { if let Some(t) = &self.look.rt { gfx::img(&t.texture, d, WHITE) } crate::search::draw_soul(self, d); self.draw_hands(d) }
        if let Some((n, t, h, looped)) = self.screen_flip.clone() { if looped || t < self.room.flip_len(&n).0 as f32 / self.room.flip_len(&n).1 {
            // scale the whole effect sheet to the screen, so that every frame keeps its place and size; a height below zero fits the sheet instead of covering the screen
            let (w, tall) = self.room.flip_sheet(&n);
            self.flip_whole(&n, self.room.frame_of(&n, t, looped), vec2(d.w / 2.0, d.h / 2.0), if h < 0.0 { d.h / tall * -h / 100.0 } else { (d.w / w).max(d.h / tall) * (h / 100.0).max(1.0) }, if h < 0.0 { 1.0 } else { 0.85 })
        } }
        if world { self.draw_hud(d) }
        if self.black.v > 0.0 { draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, self.black.v)) }
        if let Some(f) = &self.screen { let f = f.borrow(); if f.ready() { if self.can_skip && d.w > 1921.0 { gfx::framed_film(&f, d) } else { gfx::film(&f, gfx::cover(f.w as f32, f.h as f32, d), self.screen_key, WHITE) } } }
        if let Some((n, p, h, a, al)) = &self.screen_img { if let Some(t) = gfx::tex(n) { let hh = d.h * h / 100.0; let ww = hh * t.width() / t.height(); draw_texture_ex(&t, d.w * p.x / 100.0 - ww / 2.0, d.h * p.y / 100.0 - hh / 2.0, Color::new(1.0, 1.0, 1.0, al.v), DrawTextureParams { dest_size: Some(vec2(ww, hh)), rotation: a.to_radians(), ..Default::default() }) } }
        self.draw_comic(d);

        if let Some(mut e) = self.ending.take() { draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, self.ending_a.v)); e.alpha = self.ending_a.v; e.draw(stage(), Pointer::default()); if self.ending.is_none() && !(self.ending_a.v <= 0.0 && !self.ending_a.busy()) { self.ending = Some(e) } }
        if self.noise > 0.0 { for i in 0..70 { let y = rand::gen_range(0.0, d.h); draw_rectangle(0.0, y, d.w, rand::gen_range(1.0, 9.0), Color::new(1.0, 1.0, 1.0, rand::gen_range(0.02, 0.16) * self.noise)); let _ = i; } }
        if self.white.v > 0.0 { let c = self.white_col; draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(c.r, c.g, c.b, self.white.v)) }
        if self.death.is_some() { crate::menus::draw_death(self, d); let dt = self.dt; if let Some(x) = &mut self.death { x.1 += dt } }
        self.draw_labels(d);
        self.draw_talk(d);
        self.skip_tree.click.clear();
        if (self.comic.on && self.comic.skip || self.can_skip) && !self.skip { self.skip_tree.text("LabelText", "#SYS_05BTN_EVT_000"); let p = self.input.p; self.skip_tree.draw(Rect::new(d.w - 274.0, d.h - 84.0, 220.0, 60.0), p); if self.skip_tree.clicked("SkipButton") { self.se("CancelSelected"); self.skip = true } }
        over(self, d);
        self.draw_belt(d);
        self.draw_counter(d);
        drop(paper);
        for (i, t) in [t1 - t0, t2 - t1, t2.elapsed()].iter().enumerate() { self.look.cost[i] += t.as_secs_f32() * 1000.0 }
        if self.look.drew { self.look.cost[3] += (t2 - t1).as_secs_f32() * 1000.0; self.look.drawn_n += 1 }
        self.end_frame().await
    }
    pub async fn end_frame(&mut self) {
        let mut hit = None;
        if let Some((_, at)) = &self.shot { if self.frame >= *at { hit = self.shot.take() } }
        if let Some((n, _)) = hit { get_screen_data().export_png(&n); if self.log.is_empty() { crate::exit(0) } }
        if self.lit < 0.0 { let i = get_screen_data(); self.lit = i.get_image_data().iter().filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 60).count() as f32 / (i.width as f32 * i.height as f32) }
        if self.every > 0.0 && self.t >= self.every_at { self.every_at = self.t + self.every; if let Ok(d) = std::env::var("ASMO_SNAPS") { let i = get_screen_data(); let (w, h) = (i.width / 2, i.height / 2); let mut o = Image::gen_image_color(w, h, BLACK); for y in 0..h as u32 { for x in 0..w as u32 { o.set_pixel(x, y, i.get_pixel(x * 2, y * 2)) } } o.export_png(&format!("{d}/{:05.0}.png", self.t * 10.0)); } }
        let drew = self.look.drew;
        self.mind(drew);
        WIDE.store(self.m.wide, std::sync::atomic::Ordering::Relaxed);
        { let _l = crate::phone::late("part", "show"); next_frame().await; }
        self.look.pace.rest();
        crate::audio::alive();
        if is_quit_requested() { crate::exit(0) }
        self.frame += 1;
        // tests can use a fixed time step, so that two runs are identical
        let real = if let Some(k) = crate::phone::even() { k } else { get_frame_time() };
        self.frames.push(real);
        self.look.raw = real;
        self.real = real.min(0.1);
        self.dt = (real * self.fast).min(0.1 * self.fast);
        self.t += self.dt as f64;
        self.read_input();
        if self.auto { crate::selftest::drive(self) }
    }
    pub async fn wait(&mut self, sec: f32) { let mut t = 0.0; while t < sec && !self.skip { self.frame().await; t += self.dt } }
    /// Runs a script to its end.
    pub async fn run(&mut self, name: &str) -> i32 { let v = self.script(name); if v.is_null() { return 0 } let mut vm = Vm::new(&v); Box::pin(vm.run(self)).await; self.skip = false; vm.result }
    pub async fn run_with(&mut self, name: &str, args: &[(&str, i64)]) -> i32 { let v = self.script(name); if v.is_null() { return 0 } let mut vm = Vm::new(&v); for (k, x) in args { vm.args.insert(k.to_string(), *x); } Box::pin(vm.run(self)).await; self.skip = false; vm.result }
    /// Starts a script that runs in the background without blocking the game.
    pub fn side(&mut self, name: &str) { let v = self.script(name); if !v.is_null() { self.fam_side = Some(Vm::new(&v)) } }
}
impl ui::Node { pub fn n(&mut self, p: &str) -> Option<&mut ui::Node> { self.at(p) } }
