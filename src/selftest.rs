// SPDX-License-Identifier: GPL-3.0-only
//! Automatic player: plays through the game with simulated input and records the results.
use crate::game::{design, Mode, G};
use crate::save::Save;
use crate::{audio, duel, search, ui};
use macroquad::prelude::*;
use serde_json::json;

#[derive(Default)]
pub struct Notes {
    pub examined: i32, pub souls: i32, pub rounds: i32,
    walk: Option<Vec2>, next: f64, up: Option<Vec2>, played: i32, stop_turn: i32, calls: u32, aims: i32, pub mark: Option<Vec2>, pub trace: bool, last: String, goal: Option<usize>, since: f64, looks: u32, stuck: (Vec3, f64), pub limit: f64,
    /// answers to give at the next choices, then the first one
    pub picks: Vec<i32>,
}
const PREFER: [&str; 16] = ["OkButton", "YesButton", "DecideButton", "pick0", "pick1", "NavButtonRight", "Button_NewGame", "SkipButton", "BackButton", "NavButton", "OpenButton", "NextPageButton", "Button_Continue", "Button_Exit", "TitleButton", "NoButton"];
const NEVER: [&str; 7] = ["GameMenuOpenButton", "HelpButton", "HandCheckButton", "Button_Guide", "StatusCheckButton", "WB_MainGame_StatusCheckButton", "WB_Guide_Button"];

/// Replaces the real input with the automatic player's input.
pub fn drive(g: &mut G) {
    g.input = Default::default();
    g.input.p.pos = vec2(-50.0, -50.0);
    if g.notes.limit > 0.0 && g.t > g.notes.limit { println!("time limit reached"); crate::exit(0) }
    if g.notes.stop_turn > 0 && g.mode == Mode::Duel && g.s.turn >= g.notes.stop_turn { g.quit = true; return }
    if let Some(w) = g.notes.walk { g.input.walk = w; return }
    if let Some(p) = g.notes.up.take() { let i = &mut g.input; i.p.pos = p; i.p.start = p; i.p.released = true; i.tap = true; return }
    let near = if g.control { steer(g) } else { false };
    if g.t < g.notes.next { return }
    let d = design();
    let mut b: Vec<(String, Rect)> = ui::BUTTONS.with(|b| b.borrow().clone());
    if g.can_skip && std::env::var("ASMO_WATCH").is_ok() { b.clear() }
    let ok = |n: &str| !NEVER.iter().any(|x| n.split('/').any(|p| p == *x || p.starts_with("HelpButton")));
    let mut at = None;
    if let Some(n) = g.notes.picks.first().copied() { let n = format!("pick{n}"); if let Some(x) = b.iter().rev().find(|x| x.0.split('/').any(|q| q == n)) { at = Some(("pick".into(), x.1.center())); g.notes.picks.remove(0); } }
    if at.is_none() { for p in PREFER { if let Some(x) = b.iter().rev().find(|x| ok(&x.0) && x.0.split('/').any(|q| q == p)) { at = Some((p.to_string(), x.1.center())); break } } }
    if std::env::var("BTN").is_ok() && g.notes.calls % 5 == 0 { for x in &b { println!("   btn {} {:?}", x.0, x.1) } }
    // sometimes play a card before going on
    let table = b.iter().any(|x| x.0.contains("BeforeStart_V2"));
    if table && at.is_none() { g.notes.played = g.notes.played.min(1) }
    if table && !g.s.hand.is_empty() && g.notes.played < 2 && !b.iter().any(|x| x.0.contains("OkButton")) { let n = g.s.hand.len(); let i = n - 1; g.notes.played += 1; at = Some(("card".into(), duel::card_spot(n, i, d).0)) }
    if at.is_none() && !g.control { let c: Vec<usize> = (0..g.glasses.len()).filter(|i| g.glasses[*i].gone == 0.0).collect(); if !c.is_empty() && g.seated { let x = &g.glasses[c[std::env::var("ASMO_GLASS").ok().and_then(|v| v.parse().ok()).unwrap_or(g.notes.calls as usize) % c.len()]]; if let Some(p) = g.cam.project(vec3(x.x, -132.0, 141.0), d.w / d.h) { at = Some(("glass".into(), vec2(p.x * d.w, p.y * d.h))) } } }
    if let Some(m) = g.notes.mark { at = Some(("mark".into(), m)) }
    // a card that needs a glass as target
    let aim = b.iter().any(|x| x.0.contains("KnackCancelButton")) && !g.glasses.is_empty() && g.notes.aims < 6;
    if aim { g.notes.aims += 1; let c: Vec<usize> = (0..g.glasses.len()).filter(|i| g.glasses[*i].gone == 0.0 && !g.glasses[*i].open).collect(); if !c.is_empty() { let x = &g.glasses[c[g.notes.calls as usize % c.len()]]; if let Some(p) = g.cam.project(vec3(x.x, -132.0, 141.0), d.w / d.h) { at = Some(("aim".into(), vec2(p.x * d.w, p.y * d.h))) } } } else if table { g.notes.aims = 0 }
    if near { at = None; g.input.act = true }
    let (n, p) = at.unwrap_or(("tap".into(), vec2(d.w / 2.0, d.h * 0.45)));
    if n != "card" && n != "tap" && n != "glass" && n != "aim" { g.notes.played = 0 }
    g.notes.calls += 1;
    if g.notes.trace && n != g.notes.last { println!("[{:7.1}] {n}  {:?} lv{} r{} t{} coins {} me {} her {}/{} hand {:?} souls {}", g.t, g.mode, g.s.level, g.s.round, g.s.turn, g.s.coins, g.s.alcohol, g.s.fam_alcohol, g.s.fam_max, g.s.hand, g.s.souls.len()); g.notes.last = n; }
    if g.control { g.notes.next = g.t + 0.5; return }
    g.input.p.pos = p; g.input.p.start = p; g.input.p.down = true; g.input.p.pressed = true;
    g.notes.up = Some(p);
    g.notes.next = g.t + 0.45;
}
/// Walks to the interaction spots. True when the target is in focus.
fn steer(g: &mut G) -> bool {
    if g.spot_list.is_empty() { let to = vec2(6.0, 2.0) - g.pos.truncate(); g.yaw = to.y.atan2(to.x).to_degrees(); g.input.walk = vec2(0.0, 1.0); return false }
    let v: Vec<usize> = (0..g.spot_list.len()).filter(|i| g.spot_list[*i].gone == 0.0).collect();
    if v.is_empty() { return false }
    if g.notes.goal.is_none_or(|k| !v.contains(&k)) || g.t - g.notes.since > 9.0 {
        g.notes.looks += 1;
        let soul = v.iter().copied().find(|i| matches!(g.spot_list[*i].is, search::Is::Soul(_)) && g.notes.goal != Some(*i) && g.s.coins >= 50);
        let door = v.iter().copied().find(|i| g.spot_list[*i].id == if g.win { "Stool" } else { "DoorToBar" });
        let hare = v.iter().copied().find(|i| matches!(g.spot_list[*i].is, search::Is::Rabbit(_)) && std::env::var("ASMO_RABBIT").is_ok());
        g.notes.goal = hare.or(soul).filter(|_| g.notes.looks < 5).or(door).or(Some(v[g.notes.looks as usize % v.len()]));
        g.notes.since = g.t;
        if g.notes.trace { let s = &g.spot_list[g.notes.goal.unwrap()]; println!("[{:7.1}] goes to {} at {:?} from {:?}", g.t, s.id, s.at, g.pos) }
    }
    let s = &g.spot_list[g.notes.goal.unwrap()];
    let at = if s.id == "Stool" { vec3(0.0, -215.0, 160.0) } else { s.at };
    let to = at - g.cam.pos;
    g.yaw = to.y.atan2(to.x).to_degrees(); g.pitch = (to.z / to.truncate().length().max(1.0)).atan().to_degrees().clamp(-60.0, 60.0);
    let far = to.length();
    if g.t - g.notes.stuck.1 > 0.6 { let moved = g.pos.distance(g.notes.stuck.0); g.notes.stuck = (g.pos, g.t); if moved < 6.0 && far > 120.0 { g.input.walk = vec2(if (g.t * 0.5) as i64 % 2 == 0 { 1.0 } else { -1.0 }, 0.2); g.notes.next = g.t + 0.1 } }
    if far > 110.0 && g.input.walk == Vec2::ZERO { g.input.walk = vec2(((g.t * 0.9).sin() * 0.6) as f32, 1.0) }
    if far < 185.0 && g.t >= g.notes.next { g.notes.looks = if s.id == "Stool" || s.id == "DoorToBar" { 0 } else { g.notes.looks }; return true }
    false
}

pub async fn run(g: &mut G, file: &str) {
    let mut steps = vec![];
    let mut add = |n: &str, ok: bool, d: String| { println!("{n}: {} - {d}", if ok { "ok" } else { "FAILED" }); steps.push(json!({"step": n, "passed": ok, "detail": d})) };
    audio::set_muted(true);
    g.auto = true;
    for h in ["HELP_000", "HELP_010", "HELP_020", "HELP_030", "HELP_040", "HELP_060"] { g.m.seen.push(h.into()) }
    // exploration
    g.s = Save::fresh(false, false);
    g.mode = Mode::Search; g.win = true;
    search::scene(g, true);
    g.black.go(0.0, 0.0);
    g.control = true; g.yaw = 0.0;
    let from = g.pos;
    g.notes.walk = Some(vec2(0.0, 1.0));
    for _ in 0..45 { search::walk(g); g.frame().await }
    let a = g.pos.distance(from);
    let mut far = 0.0f32;
    for i in 0..240 { g.dt = 0.05; g.yaw = (i / 60) as f32 * 90.0; search::walk(g); far = far.max(g.pos.distance(from)); if i % 8 == 0 { g.frame().await } }
    let kept = g.pos.x.abs() < 900.0 && g.pos.y.abs() < 500.0;
    add("move", a > 20.0 && far > 60.0 && kept, format!("walked {a:.0} units forward, got {far:.0} units away, the walls held: {kept}"));
    // one full turn of the duel
    g.notes.walk = None; g.control = false;
    g.s = Save::fresh(false, false);
    g.notes.stop_turn = 2;
    g.fast = 3.0;
    g.mode = Mode::Duel; g.changed = false; g.quit = false;
    duel::scene(g);
    let (c0, h0) = (g.s.coins, g.s.drunk_total);
    duel::run(g).await;
    let (turn, over) = (g.s.turn, g.changed);
    let drank = g.s.fam_alcohol != 0 || g.s.alcohol != 0 || g.s.drunk_total != h0;
    g.quit = false; g.changed = false; g.notes.stop_turn = 0; g.fast = 1.0;
    add("act", (turn >= 2 || over) && drank && g.s.coins != c0, format!("chose bottles and a glass, both drank: player {} of {}, the hostess {} of {}, coins {c0} -> {}", g.s.alcohol, duel::my_max(g), g.s.fam_alcohol, g.s.fam_max, g.s.coins));
    // compare with what the screen shows
    g.auto = false;
    g.hud = true; g.coin_ui = true; g.glasses.clear(); g.board.go(0.0, 0.0); g.black.go(0.0, 0.0);
    duel::show_scores(g, 0.0);
    g.coin_shown = g.s.coins as f32; g.coin_note.1 = 0.0;
    for _ in 0..20 { g.frame().await }
    g.lit = -1.0;
    g.frame().await;
    let mut read = |p: &str| g.board_tree.n(p).x.clone();
    let (her, me) = (read("Score_Fam/TextBlock_Score"), read("Score_Player/TextBlock_Score"));
    let coin = g.hud_tree.n("WB_Coin/Money_text").x.clone();
    let lit = g.lit;
    let ok = her == g.s.fam_alcohol.to_string() && me == g.s.alcohol.to_string() && coin == g.s.coins.to_string() && lit > 0.1;
    add("hud", ok, format!("the board shows the hostess {her} and you {me}, the purse shows {coin}, {:.0}% of the picture is lit", lit * 100.0));
    let _ = std::fs::write(file, serde_json::to_string_pretty(&json!({"version": 1, "steps": steps})).unwrap_or_default());
}
