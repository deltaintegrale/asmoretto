// SPDX-License-Identifier: GPL-3.0-only
//! Exploring the bar and the rest room between duels: walking, souls, rabbits, doors, notes.
use crate::audio;
use crate::duel;
use crate::game::G;
use crate::gfx;
use crate::menus;
use crate::room::{Extra, What};
use crate::ui::{self, Pointer, Tree};
use macroquad::prelude::*;
use serde_json::Value;

/// One interaction spot.
#[derive(Clone, Debug, PartialEq)]
pub enum Is { Script(String), Soul(String), Rabbit(Option<String>), Key }
#[derive(Clone, Debug)]
pub struct Spot { pub id: String, pub actor: String, pub at: Vec3, pub text: String, pub is: Is, pub gone: f32, pub t0: f32 }

const WALK: f32 = 280.0;
/// Distance between two footsteps: 118 per minute at normal speed.
pub const STEP: f32 = WALK * 60.0 / 118.0;
const RABBIT: &str = "~rabbit~";
/// Where a plush rabbit sits and which note it brings: on a win or a loss, with these notes already found or not yet found.
struct Hide { spots: &'static [&'static str], notes: &'static [&'static str], chance: f32, win: bool, after: Option<&'static str>, level: i32 }
const HIDES: [Hide; 5] = [
    Hide { spots: &["RabbitArmorStool"], notes: &["Memo000"], chance: 1.0, win: true, after: None, level: 0 },
    Hide { spots: &["RabbitBarTable", "RabbitBox", "RabbitFamRoomSide", "RabbitUnderFamTable", "RabbitTreasureBox"], notes: &["Memo010", "Memo020", "Memo030", "Memo040", "Memo050", "Memo060", "Memo070", "Memo080", "Memo090", "Memo110"], chance: 0.5, win: true, after: Some("Memo000"), level: 0 },
    Hide { spots: &["RabbitToilet"], notes: &["Memo100"], chance: 1.0, win: false, after: Some("Memo000"), level: 0 },
    Hide { spots: &["RabbitBox"], notes: &["Memo120"], chance: 1.0, win: true, after: None, level: 3 },
    Hide { spots: &["RabbitFamRoomChair"], notes: &["Memo140"], chance: 1.0, win: true, after: None, level: 0 },
];
/// Places and chance of a rabbit with coins only, once every note is found.
const COIN_HIDES: [&str; 4] = ["RabbitBarTable", "RabbitFamRoomSide", "RabbitUnderFamTable", "RabbitTreasureBox"];
const COIN_CHANCE: f32 = 0.5;
/// The same in the 99 Showdowns, where no rabbit brings a note.
const HELL_HIDES: [&str; 4] = ["RabbitBarTable", "RabbitBox", "RabbitUnderFamTable", "RabbitToilet"];
const HELL_CHANCE: f32 = 0.3;
const REACH: f32 = 190.0;
/// Places where the drawn souls can hide. The special ones have their own places (`FixedSpotCandidates`).
const HIDDEN: [&str; 4] = ["PaintingLeft", "PaintingRight", "Gramophone", "Armor"];
/// Souls drawn after a win, besides the special ones.
const DRAWN: usize = 3;
/// Radius of the player next to a person.
const GIRTH: f32 = 34.0;

pub fn warp(g: &mut G, p: &str) {
    let (at, yaw) = match p { "Lose" => (vec3(-1411.0, -633.0, -500.0), 150.0), "OP_EnterBar" => (vec3(540.0, 18.0, 94.0), 180.0), "OP_DoorInSide" => (vec3(610.0, -66.0, 94.0), 180.0), "OP_DoorOutSide" => (vec3(690.0, -150.0, 94.0), 180.0), _ => (vec3(0.0, 0.0, 94.0), -90.0) };
    g.pos = at; g.yaw = yaw; g.pitch = 0.0; g.seated = false;
}
pub fn enter_room(g: &mut G, on: bool) { g.in_fam_room = on; if on { g.se("SearchFocus"); } }

/// Puts the player in the bar (won) or in the rest room (lost).
pub fn scene(g: &mut G, win: bool) {
    g.win = win; g.seated = false; g.hud = false; g.fam_in = false; g.in_fam_room = false;
    g.glasses.clear(); g.hands.on = false; g.board.go(1.0, 0.0); g.shelf.go(1.0, 0.0);
    g.off.go(Vec3::ZERO, 0.0); g.rot.go(Vec3::ZERO, 0.0);
    let f = g.m.fov; g.fov.go(f, 0.0); g.focus.go(0.0, 0.0);
    g.drunk_on = g.drunk_on && g.m.effects; if g.drunk.b > 2.0 { g.drunk.go(2.0, 0.0) } g.vig.go(0.4, 0.0);
    g.lights(if win { "search" } else { "lose" });
    let here = win && !g.s.in_room; g.level("LV_Sandbox_SearchMode_Fam", here);
    warp(g, if win { "AfterInteractGlass" } else { "Lose" });
}
/// Applies the result of the duel and hides the souls.
pub fn begin(g: &mut G, win: bool) {
    let away = win && duel::retreats(g);
    let s = &mut g.s;
    s.mid = false; s.kiss = false; s.win = win; s.stage = "search".into(); s.bar_drink = false; s.now.clear(); s.found.clear(); s.got.clear();
    if win { s.wins += 1; s.round += 1; } else { s.lp = (s.lp - 1).max(0); }
    s.alcohol = 0; s.fam_alcohol = 0; s.rules.clear();
    // clear the score board: the next round starts at zero
    for i in [0, 2] { g.score[i].go(0.0, 0.0) }
    if away { g.s.in_room = true }
    let mut left: Vec<String> = hide_souls(g, win);
    if let Ok(v) = std::env::var("ASMO_FOUND") { left = v.split(',').map(|s| s.to_string()).collect() }
    g.s.found = left;
    g.spot_list.clear();
}
fn owned(g: &G, n: &str) -> bool { g.s.souls.iter().any(|s| s == n) }
fn can_appear(g: &G, n: &str, win: bool) -> bool {
    let a = g.asset(n);
    let c = &a["AppearCondition"];
    if a["Category"].as_str().is_some() && owned(g, n) { return false }
    if (a["AppearOn"] == "Lose") == win { return false }
    if let Some(m) = c["MinGameLevel"].as_i64() { if (g.s.level as i64) < m { return false } }
    if let Some(l) = c["AllowedGameLevels"].as_array() { if !l.iter().any(|x| x.as_i64() == Some(g.s.level as i64)) { return false } }
    if let Some(w) = c["RequiredLevelWinCount"].as_i64() { if (g.s.wins as i64) < w { return false } }
    if let Some(w) = c["RequiredUnlockedSpecialDrinkCount"].as_i64() { if (duel::unlocked(g).len() as i64) < w { return false } }
    if let Some(t) = c["RequiredTipID"].as_str() { if !g.m.tips.iter().any(|x| x == t) { return false } }
    for r in c["RequiredSoulIDs"].as_array().into_iter().flatten() { if !g.s.souls.iter().any(|s| g.asset(s)["SoulID"] == *r) { return false } }
    true
}
/// "place=soul" for every hidden soul of this visit.
fn hide_souls(g: &G, win: bool) -> Vec<String> {
    let all: Vec<String> = g.db["assets"].as_object().into_iter().flatten().filter(|(k, _)| k.starts_with("DA_Soul_")).map(|(k, _)| k.clone()).filter(|k| can_appear(g, k, win)).collect();
    let mut out = vec![];
    let mut have: Vec<String> = vec![];
    let taken = |out: &Vec<String>, at: &str| out.iter().any(|o| o.split('=').next() == Some(at));
    for n in &all {
        if g.asset(n)["bGuaranteedWhenAvailable"] != true { continue }
        let at: Vec<String> = g.asset(n)["FixedSpotCandidates"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| !taken(&out, x)).map(|x| x.to_string()).collect();
        if !at.is_empty() { out.push(format!("{}={n}", at[rand::gen_range(0, at.len())])); have.push(n.clone()) }
    }
    if !win { return out }
    let mut free: Vec<&str> = HIDDEN.iter().copied().filter(|h| !taken(&out, h)).collect();
    let count = out.len() + DRAWN;
    let uniq: Vec<&String> = all.iter().filter(|n| g.asset(n)["Category"] == "Unique" && g.asset(n)["AppearOn"] != "Lose").collect();
    let comm: Vec<&String> = all.iter().filter(|n| g.asset(n)["Category"].is_null()).collect();
    let plain = |g: &G, have: &Vec<String>| -> Option<String> {
        let unique = rand::gen_range(0, 100) < 80;
        for list in if unique { [&uniq, &comm] } else { [&comm, &uniq] } {
            let w: Vec<f32> = list.iter().map(|n| { let a = g.asset(n); let series = a["DrawSeriesID"].as_str(); if have.contains(n) || series.is_some() && have.iter().any(|h| g.asset(h)["DrawSeriesID"].as_str() == series) { 0.0 } else { a["DrawWeight"].as_f64().unwrap_or(1.0) as f32 } }).collect();
            if let Some(k) = duel::pick(&w) { return Some(list[k].clone()) }
        }
        None
    };
    while out.len() < count && !free.is_empty() {
        let at = free.remove(rand::gen_range(0, free.len()));
        let Some(n) = plain(g, &have) else { break };
        out.push(format!("{at}={n}")); have.push(n);
    }
    out
}
fn actor_list(g: &G) -> Vec<(String, String, Vec3, Value)> {
    let mut v = vec![];
    if let Some(l) = g.room.levels.iter().find(|l| l.name.ends_with("InteractObject")) { for (k, a) in l.actors.as_object().into_iter().flatten() {
        let m = crate::room::mat(&a["m"]);
        v.push((k.clone(), a["c"].as_str().unwrap_or("").to_string(), m.w_axis.truncate(), a["p"].clone()));
    } }
    v
}
/// Chooses the rabbits of a visit among the `free` places: (place, note).
fn rabbits(g: &G, free: &[String]) -> Vec<(String, Option<String>)> {
    let roll = |p: f32| rand::gen_range(0.0f32, 1.0) < p;
    let any = |v: &[&str]| -> Option<String> { (!v.is_empty()).then(|| v[rand::gen_range(0, v.len())].to_string()) };
    let has = |n: &str| g.m.tips.iter().any(|t| t == n);
    let there = |n: &str| free.iter().any(|f| f == n);
    let mut out: Vec<(String, Option<String>)> = vec![];
    if g.s.level == 5 {
        let v: Vec<&str> = HELL_HIDES.into_iter().filter(|n| there(n)).collect();
        if roll(HELL_CHANCE) { if let Some(n) = any(&v) { out.push((n, None)) } }
        return out;
    }
    let open = |h: &Hide| h.win == g.win && g.s.level >= h.level && h.after.is_none_or(has) && h.notes.iter().any(|n| !has(n));
    // a rabbit with one possible place keeps it for itself
    let kept: Vec<&str> = HIDES.iter().filter(|h| h.spots.len() == 1 && open(h)).map(|h| h.spots[0]).collect();
    for h in HIDES.iter().filter(|h| open(h)) {
        let spots: Vec<&str> = h.spots.iter().copied().filter(|n| there(n) && !out.iter().any(|o| o.0 == *n) && (h.spots.len() == 1 || !kept.contains(n))).collect();
        let notes: Vec<&str> = h.notes.iter().copied().filter(|n| !has(n)).collect();
        if spots.is_empty() || !roll(h.chance) { continue }
        if let Some(n) = any(&spots) { out.push((n, any(&notes))) }
    }
    if g.win && HIDES.iter().all(|h| h.notes.iter().all(|n| has(n))) && roll(COIN_CHANCE) {
        let v: Vec<&str> = COIN_HIDES.into_iter().filter(|n| there(n) && !out.iter().any(|o| o.0 == *n)).collect();
        if let Some(n) = any(&v) { out.push((n, None)) }
    }
    out
}
/// Collects everything that can be examined during this visit.
pub fn place(g: &mut G) {
    let mut list = vec![];
    let points: Vec<(String, String, bool, String)> = g.db["assets"].as_object().into_iter().flatten().filter(|(k, _)| k.starts_with("DA_InteractPoint_")).map(|(_, a)| (a["SpotID"].as_str().unwrap_or("").to_string(), a["Script"].as_str().unwrap_or("").to_string(), a["bIsEnabled"] != false, a["AppearOn"].as_str().unwrap_or("").to_string())).collect();
    let mut holes = vec![];
    for (actor, class, at, p) in actor_list(g) {
        let id = p["InteractPointID"].as_str().unwrap_or("").to_string();
        let text = p["InteractActionText"].as_str().unwrap_or("#SYS_05BTN_INT_000").to_string();
        let low = at.z < -200.0;
        if class.contains("Rabbit") {
            if low == g.win { continue }
            if let Some(k) = p["RequiredKeyItemID"].as_str() { if !g.s.has(k) { continue } }
            holes.push(Spot { id, actor, at, text, is: Is::Rabbit(None), gone: 0.0, t0: g.t as f32 });
            continue;
        }
        if !class.contains("InteractObjectReward") || low == g.win { continue }
        let mut add = |is: Is| list.push(Spot { id: id.clone(), actor: actor.clone(), at, text: text.clone(), is, gone: 0.0, t0: g.t as f32 });
        let may = |n: &str| HIDDEN.contains(&id.as_str()) || g.asset(n)["FixedSpotCandidates"].as_array().into_iter().flatten().any(|x| *x == *id);
        if let Some(s) = g.s.found.iter().find_map(|f| f.strip_prefix(&format!("{id}="))).filter(|n| may(n)) { add(Is::Soul(s.to_string())); continue }
        if let Some((_, sc, en, on)) = points.iter().find(|q| q.0 == id) {
            if *en && (on != "Win" || g.win) && (on != "Lose" || !g.win) { add(if id.starts_with("KeyItemSpot") || id.starts_with("SpecialPoint") { Is::Key } else { Is::Script(sc.clone()) }) }
        }
    }
    // a loaded save finds its rabbits at the same places
    let sit: Vec<(String, Option<String>)> = if g.resumed { g.s.found.iter().filter_map(|f| f.strip_prefix(RABBIT)).map(|f| { let (n, m) = f.split_once('=').unwrap_or((f, "")); (n.to_string(), (!m.is_empty()).then(|| m.to_string())) }).collect() }
        else { rabbits(g, &holes.iter().map(|h| h.id.clone()).collect::<Vec<_>>()) };
    g.s.found.retain(|f| !f.starts_with(RABBIT));
    for (n, m) in sit {
        let Some(k) = holes.iter().position(|h| h.id == n || h.actor == n) else { continue };
        let mut r = holes.swap_remove(k);
        g.s.found.push(format!("{RABBIT}{}={}", r.id, m.as_deref().unwrap_or("")));
        r.is = Is::Rabbit(m);
        list.push(r);
    }
    g.spot_list = list;
}
fn key_of(id: &str) -> (&'static str, &'static str) { match id { "KeyItemSpot00" => ("KEY_SILVER", "T_KEY_I_00_SilverKey"), "KeyItemSpot01" => ("KEY_GOLD", "T_KEY_I_01_GoldKey"), _ => ("KEY_AUREA_FRAGMENT", "T_KEY_I_02_AureaKey") } }

/// Sprites of the souls, rabbits and keys in the room.
pub fn things(g: &mut G) -> Vec<Extra> {
    let mut v = vec![];
    g.room.blank = [("ToiletPainting", "MI_SPECIALART_010"), ("BarPainting", "MI_SPECIALART_020")].iter().filter(|p| !painted(g, p.0)).map(|p| p.1).collect();
    // the game's own placeholder sprites are not drawn
    let names: Vec<String> = g.room.items.iter().filter(|i| i.actor.starts_with("?BP_InteractObject")).map(|i| i.actor.clone()).collect();
    for n in names { g.room.over.insert(n, (true, Mat4::IDENTITY)); }
    g.room.over.insert("BP_LookPlayerCamera_C_1".into(), (true, Mat4::IDENTITY));
    let eye = g.cam.pos;
    let t = g.t as f32;
    let face = |p: Vec3| -> Mat4 { let d = (eye - p) * vec3(1.0, 1.0, 0.0); let d = d.normalize_or_zero(); Mat4::from_cols(vec4(-d.y, d.x, 0.0, 0.0) * -1.0, vec4(d.x, d.y, 0.0, 0.0), vec4(0.0, 0.0, 1.0, 0.0), p.extend(1.0)) };
    if standing(g) {
        let tex = if g.s.level == 4 { "T_FAM_STAND2_I_TYPEA" } else { "T_FAM_STAND1_I_TYPEA" };
        v.push(Extra { m: face(vec3(0.0, -244.0, 106.8)) * Mat4::from_scale(vec3(111.0, 1.0, 215.6)), what: What::Tex(tex.into()), tint: [1.12, 1.08, 1.12, 1.0], order: 0.0 });
    }
    if g.seated && g.s.level > 0 || !g.seated { if !g.event_flags.contains("keys_hidden") && g.mode != crate::game::Mode::Title {
        for (a, c, at, p) in if g.s.keys.is_empty() { vec![] } else { actor_list(g) } { let id = p["InteractPointID"].as_str().unwrap_or(""); if c.contains("Reward") && (id.starts_with("KeyItemSpot") || id == "SpecialPoint00") { let k = key_of(id); if g.s.has(k.0) { let m = face(at + vec3(0.0, 0.0, 8.8)); v.push(Extra { m: m * Mat4::from_scale(vec3(11.0, 1.0, 11.0)), what: What::Tex(k.1.into()), tint: [1.0; 4], order: 2.0 }) } } let _ = a; }
    } }
    if g.seated { return v }
    for s in &g.spot_list {
        if s.gone > 1.0 { continue }
        match &s.is {
            Is::Rabbit(_) => {
                if s.gone > 0.0 { let n = "PF_RabbitSmoke_Temp"; let fr = g.room.frame_of(n, s.gone, false); if s.gone < 0.5 { v.push(Extra { m: face(s.at), what: What::Flip(n.into(), fr), tint: [1.0; 4], order: 7.0 }) } }
                else { let hop = (t * 5.0).sin().max(0.0) * 1.5; let spr = g.room.sprite("S_Rabbit_Temp"); if let Some((tx, r, _)) = spr { let (w, h) = ((r[2] - r[0]).abs(), (r[1] - r[3]).abs()); v.push(Extra { m: face(s.at + vec3(0.0, 0.0, hop)) * Mat4::from_scale(vec3(w, 1.0, h)), what: What::Tex(tx), tint: g.room.items.iter().find(|i| i.actor == s.actor && i.name == "RabbitSprite").map(|i| i.tint).unwrap_or([0.8, 0.8, 0.8, 1.0]), order: 6.0 }) } }
            }
            _ => {}
        }
    }
    v
}

/// The soul being talked to: it floats in the centre of the screen, about a fifth of its width.
pub fn draw_soul(g: &G, d: Rect) {
    if g.seated || g.ghost.1.v <= 0.0 { return }
    let Some((s, n)) = g.spot_list.iter().find_map(|s| match &s.is { Is::Soul(n) if s.id == g.ghost.0 && s.gone <= 1.0 => Some((s, n)), _ => None }) else { return };
    let f = g.db["assets"][n]["IconFlipbook"].as_str().unwrap_or("PF_GHOST_A");
    let t = g.t as f32;
    let a = (1.0 - s.gone * 1.5).clamp(0.0, 1.0) * g.ghost.1.v;
    // above the text during the offer, lower between the hands when they close on it
    thread_local! { static Y: std::cell::Cell<f32> = const { std::cell::Cell::new(0.41) }; }
    let y = Y.with(|y| { let to = if g.can_skip { 0.55 } else { 0.41 }; y.set(if g.ghost.1.v < 0.1 { to } else { y.get() + (to - y.get()) * (g.dt * 5.0).min(1.0) }); y.get() });
    g.flip_whole(f, g.room.frame_of(f, t, true), vec2(d.w / 2.0, d.h * y + (t * 1.3).sin() * 9.0), 0.58, a);
}

/// The special paintings must be viewed in order: each stays black until the previous one was seen.
fn painted(g: &G, id: &str) -> bool { let had = |n: &str| g.s.paintings.iter().any(|p| p == n); match id { "ToiletPainting" => had("FamRoomPainting") || had(id), "BarPainting" => had("ToiletPainting") || had(id), _ => true } }
fn seen(g: &G, s: &Spot) -> bool { s.gone == 0.0 && match &s.is { Is::Key => g.s.has(key_of(&s.id).0), Is::Script(_) => match s.id.as_str() { "Stool" => !g.in_fam_room, "FamRoomPainting" => g.in_fam_room, "FamRoomDoorInside" => g.in_fam_room, "ToiletPainting" | "BarPainting" => painted(g, &s.id), "BackRoomDoor" => !g.in_fam_room, _ => true }, _ => true } }
/// Glow colours: light blue for hiding places of souls, magenta for the object in focus.
pub fn marks(g: &G) -> Vec<(usize, [f32; 3])> {
    if !g.spots || g.seated { return vec![] }
    let t = g.t as f32 * std::f32::consts::TAU;
    let mut v = vec![];
    for (i, s) in g.spot_list.iter().enumerate() {
        if s.gone > 0.0 || matches!(s.is, Is::Rabbit(_)) { continue }
        let col = if g.marked == Some(i) { let k = 0.86 + 0.14 * (t / 0.9).sin(); [k, 0.1 * k, 0.9 * k] }
            else if matches!(s.is, Is::Soul(_)) { let k = 0.42 + 0.14 * (t / 2.8).sin(); [0.225 * k, 0.375 * k, k] }
            else if matches!(s.id.as_str(), "DoorToBar" | "BookPile") { [0.4; 3] } else { continue };
        for q in g.room.whole(if s.id == "Stool" { vec3(0.0, -215.0, 160.0) } else { s.at }) { v.retain(|x: &(usize, [f32; 3])| x.0 != q || g.marked != Some(i)); if !v.iter().any(|x| x.0 == q) { v.push((q, col)) } }
    }
    v
}
/// The object in the player's focus.
fn focus(g: &G) -> Option<usize> {
    let c = &g.cam;
    let (f, _, _) = c.axes();
    let mut best = (0.86f32, None);
    for (i, s) in g.spot_list.iter().enumerate() {
        if !seen(g, s) { continue }
        let at = if s.id == "Stool" { vec3(0.0, -215.0, 160.0) } else { s.at };
        let d = at - c.pos;
        let l = d.length();
        if l > if s.id == "Stool" { 260.0 } else { REACH } { continue }
        let k = d.normalize().dot(f) + 0.05 * (1.0 - l / REACH) + if matches!(s.is, Is::Soul(_) | Is::Rabbit(_)) { 0.03 } else { 0.0 };
        if k > best.0 { best = (k, Some(i)) }
    }
    best.1
}
/// True when the hostess stands in the bar during the exploration.
pub fn standing(g: &G) -> bool { !g.seated && !g.fam_in && g.room.levels.iter().any(|l| l.on && l.name.ends_with("SearchMode_Fam")) }
/// Her body: centre and radius of the upright capsule around her.
pub const BODY: (Vec2, f32) = (vec2(0.0, -244.0), 30.0);
pub fn walk(g: &mut G) -> f32 {
    let i = g.input;
    let k = g.m.look;
    g.yaw += i.look.x * k; g.pitch = (g.pitch - i.look.y * k * if g.m.invert { -1.0 } else { 1.0 }).clamp(-70.0, 70.0);
    if i.walk.length() < 0.05 { return 0.0 }
    let v = i.walk.clamp_length_max(1.0) * WALK * g.m.walk * g.dt;
    let (s, c) = g.yaw.to_radians().sin_cos();
    let d = vec3(c, s, 0.0) * v.y + vec3(-s, c, 0.0) * v.x;
    let fl = &g.room.floors[(g.pos.z < -200.0) as usize];
    let r = 20.0;
    let from = g.pos;
    let stuck = fl.blocked(from, r);
    let n = (d.length() / 4.0).ceil().max(1.0);
    let mut p = from;
    let body = standing(g) && from.z > -200.0;
    for _ in 0..n as usize {
        let (q, was) = (d / n, p);
        for w in [vec3(q.x, 0.0, 0.0), vec3(0.0, q.y, 0.0)] { if stuck || !fl.blocked(p + w, r) { p += w } }
        // the hostess blocks the way: slide around her
        let (c, far) = (BODY.0, BODY.1 + GIRTH);
        let v = p.truncate() - c;
        if body && v.length() < far {
            let e = c + v.normalize_or_zero() * far;
            let e = vec3(e.x, e.y, p.z);
            p = if stuck || !fl.blocked(e, r) { e } else { was };
        }
    }
    g.pos = p;
    (p - from).length()
}
/// Draws the prompt, the name of the object in focus and the joystick.
fn hints(g: &mut G, d: Rect, prompt: &mut Tree, at: Option<usize>, fade: f32) {
    let c = vec2(d.w / 2.0, d.h / 2.0);
    draw_circle(c.x, c.y, 5.0, Color::new(0.0, 0.0, 0.0, 0.5)); draw_circle(c.x, c.y, 3.0, Color::new(1.0, 1.0, 1.0, 0.8));
    crate::pad::draw(g, at.is_some());
    prompt.n("Overlay_31").show(fade > 0.0); prompt.alpha = fade;
    prompt.n("KeyGlyph").show(!g.pad.touch);
    if let Some(i) = at { let t = ui::tr(&g.spot_list[i].text); prompt.text("TextBlock_55", &t); prompt.text("KeyGlyph", "E"); }
    let p = g.input.p;
    prompt.draw(d, p);
}
pub async fn run(g: &mut G) {
    g.changed = false;
    place(g);
    if !g.resumed { g.s.store(); g.s.mark("search"); g.toast = 2.0 }
    if g.resumed || g.win { let s = if g.win { "CS_Search_StartFromWin" } else { "CS_Search_StartFromLose" }; g.run(s).await } else { g.run("CS_Search_StartFromLose").await };
    if duel::over(g) { return }
    if g.black.b > 0.5 { g.black.go(0.0, 0.6) }
    g.resumed = false;
    g.control = true; g.spots = true; g.coin_ui = false;
    // tests can start at a chosen place, with a chosen soul
    if let Ok(v) = std::env::var("ASMO_AT") { let v: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect(); if v.len() == 5 { g.pos = vec3(v[0], v[1], v[2]); g.yaw = v[3]; g.pitch = v[4] } }
    let l = g.asset(&format!("DA_GameLevel_0{}", g.s.level))["SearchBGM"].as_str().unwrap_or("bgm070").to_string();
    audio::bgm(&if g.win { l } else { "bgm070".into() }, 1.5, 0.8, true); audio::bgm_volume(1.0, 0.6);
    let mut banner = Tree::new("WB_SearchLevelRoundBanner");
    banner.text("TextBlock_Level", &ui::trf("#SYS_05BTN_TURN_000", &g.s.level.to_string())); banner.text("TextBlock_Round", &ui::trf("#SYS_05BTN_TURN_010", &g.s.round.to_string()));
    let mut prompt = Tree::new("WB_InteractInputButton");
    let mut aura = 0u32;
    let (mut shown, mut fade) = (0.0f32, 0.0f32);
    let (mut last, mut far, mut foot, mut near) = (None, 0.0f32, false, 0);
    while !duel::over(g) {
        let moved = walk(g);
        far += moved;
        if far > STEP { far = 0.0; foot = !foot; let n = format!("Footstep_{}_{}", if g.pos.z < -200.0 { "Toilet" } else { "Bar" }, if foot { "L" } else { "R" }); g.se(&n); }
        if moved > 0.0 && !g.guide.is_empty() { g.guide.clear() }
        let at = focus(g);
        if !g.fingers.is_empty() && g.frame % 30 == 0 { eprintln!("frame {} at {:.0},{:.0} facing {:.0},{:.0} sees {:?}", g.frame, g.pos.x, g.pos.y, g.yaw, g.pitch, at.map(|i| g.spot_list[i].id.clone())) }
        g.marked = at;
        shown += g.dt;
        fade = (fade + if at.is_some() { g.dt / 0.15 } else { -g.dt / 0.25 }).clamp(0.0, 1.0);
        banner.root.rt[0] = if shown < 0.1 { 600.0 * (1.0 - shown / 0.1) } else { 700.0 * ((shown - 4.0) / 0.2).max(0.0).powi(2) };
        if at != last { if at.is_some() { g.se("SearchFocus"); } last = at }
        // humming sound of a nearby soul
        let soul = g.spot_list.iter().any(|s| matches!(s.is, Is::Soul(_)) && s.gone == 0.0 && (s.at - g.cam.pos).length() < 240.0);
        if soul && aura == 0 { aura = g.se_as("SoulAura_Loop", "aura", true) } else if !soul && aura != 0 { audio::stop(aura, 0.4); aura = 0 }
        near = doors(g, near);
        let (pr, bn) = (&mut prompt, &mut banner);
        g.paint(&mut |g, d| { if shown < 4.3 { bn.draw(d, Pointer::default()) } hints(g, d, pr, at, fade) }).await;
        if menus::poll(g).await { continue }
        let Some(i) = at else { continue };
        // touch: on the prompt or on the object itself
        let hit = g.input.p.released && (g.input.p.pos - g.input.p.start).length() < 40.0 && { let d = crate::game::design(); let r = prompt.rect_of("Overlay_31"); Rect::new(r.x - 30.0, r.y - 45.0, r.w + 60.0, r.h + 100.0).contains(g.input.p.pos) || !g.pad.touch && g.cam.project(if g.spot_list[i].id == "Stool" { vec3(0.0, -215.0, 160.0) } else { g.spot_list[i].at }, d.w / d.h).is_some_and(|p| (vec2(p.x * d.w, p.y * d.h) - g.input.p.pos).length() < 230.0) };
        if !(hit || g.input.act) { continue }
        let old = g.s.json();
        examine(g, i).await;
        fade = 0.0;
        if duel::over(g) { break }
        if g.s.json() != old { g.s.store(); g.toast = 2.0 }
        g.control = true; last = None;
    }
    if aura != 0 { audio::stop(aura, 0.3) }
    g.control = false; g.spots = false; g.marked = None; g.ghost.1.go(0.0, 0.0); g.guide.clear();
}
/// Short messages at the locked doors.
fn doors(g: &mut G, was: i32) -> i32 {
    if g.pos.z < -200.0 || g.in_fam_room { return 0 }
    let now = if g.pos.distance(vec3(690.0, -115.0, 94.0)) < 130.0 { 1 } else if g.pos.distance(vec3(-395.0, 22.0, 94.0)) < 95.0 { 2 } else { 0 };
    if now == was { return now }
    match now {
        1 => if g.s.in_room { g.belt = ("#SYS_BAR_FAMROOM_DOOR".into(), 2.6) } else if g.s.has("KEY_GOLD") { let k = if g.s.level >= 3 { "BAR_F_NEXTBATTLE_PHASE020_000" } else { "BAR_F_NEXTBATTLE_PHASE000_100" }; g.say(&format!("#{k}"), true, Some(k), 0.0, 1.0) } else { g.belt = ("#SYS_BAR_DOOR".into(), 2.6) },
        2 => { g.belt = ("#SYS_BAR_TOILET_DOOR".into(), 2.6) }
        _ => {}
    }
    now
}
async fn examine(g: &mut G, i: usize) {
    let s = g.spot_list[i].clone();
    g.control = false; g.pad.clear();
    g.notes.examined += 1;
    match s.is {
        Is::Script(sc) => {
            g.se("CheckButton");
            if s.id == "DoorToBar" { let done = g.m.endings.contains(&5); if g.s.level != 5 && rand::gen_range(0.0f32, 1.0) < if done { 0.05 } else { 0.5 } && !g.event_flags.contains("end5") && g.s.drunk_total > 60 { g.event_flags.insert("trip".into()); } }
            g.run(&sc).await;
        }
        Is::Key => { let k = match s.id.as_str() { "KeyItemSpot00" => "CS_Search_KeyItem_Silver", "KeyItemSpot01" => "CS_Search_KeyItem_Gold", _ => "CS_Search_KeyItem_AureaFragment" }; g.se("CheckButton"); g.run(k).await; }
        Is::Rabbit(memo) => {
            if memo.is_some() { g.event_flags.insert("rabbit_memo".into()); } else { g.event_flags.remove("rabbit_memo"); }
            g.memo = memo;
            g.soul = s.id.clone();
            let mine = format!("{RABBIT}{}=", s.id);
            g.s.found.retain(|f| !f.starts_with(&mine));
            g.run("CS_Search_Rabbit").await;
        }
        Is::Soul(n) => {
            g.se("Soul_Interact");
            g.soul = n.clone();
            g.ghost = (s.id.clone(), crate::game::Tw::new(0.0)); g.ghost.1.go(1.0, 0.35);
            let r = g.run("CS_Search_InteractSoul").await;
            g.talk.on = false;
            if duel::over(g) { return }
            if r == 1 { swallow(g, &s.id, &n).await } else { g.se("CancelSelected"); g.ghost.1.go(0.0, 0.35); }
        }
    }
}
async fn swallow(g: &mut G, spot: &str, n: &str) {
    let a = g.asset(n).clone();
    let cost = a["RequiredCoin"].as_i64().unwrap_or(0) as i32;
    if cost > 0 { g.coins(-cost); g.se("LoseCoins"); }
    g.s.found.retain(|f| !f.starts_with(&format!("{spot}=")));
    let sc = a["AcquireScript"].as_str().unwrap_or("CS_Search_AcquireSoul").to_string();
    gain(g, n);
    g.notes.souls += 1;
    g.run(&sc).await;
    vanish(g);
}
pub fn vanish(g: &mut G) { g.ghost.1.go(0.0, 0.0); let n = g.soul.clone(); for s in &mut g.spot_list { if s.gone == 0.0 && (matches!(&s.is, Is::Soul(x) if *x == n) || s.id == n) { s.gone = 0.001 } } }
/// Applies the bonus of an absorbed soul.
pub fn gain(g: &mut G, n: &str) {
    let a = g.asset(n).clone();
    g.s.got.push(n.into());
    if a["Category"].is_null() { g.s.next.push(n.into()); return }
    if !owned(g, n) { g.s.souls.push(n.into()) }
    let e = &a["AcquireEffect"];
    for k in e["GrantKeyItems"].as_array().into_iter().flatten() { if let Some(id) = g.asset(k.as_str().unwrap_or(""))["KeyItemID"].as_str().map(|s| s.to_string()) { give_key(g, &id) } }
    let to = e["RankUpTo"].as_i64().unwrap_or(1) as i32;
    for c in e["RankUpSkillItems"].as_array().into_iter().flatten() { if let Some(id) = c.as_str().and_then(|s| s.rsplit('_').next()).and_then(|s| s.parse::<i32>().ok()) { while g.s.rank(id) < to { g.s.rank_up(id) } } }
}
pub fn give_key(g: &mut G, id: &str) { if !g.s.has(id) { g.s.keys.push(id.into()) } if !g.s.ever_keys.iter().any(|k| k == id) { g.s.ever_keys.push(id.into()) } }
pub fn preload(g: &G) { for n in ["T_FAM_STAND1_I_TYPEA", "T_KEY_I_00_SilverKey"] { gfx::preload(n) } let _ = g; }
