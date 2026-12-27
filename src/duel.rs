// SPDX-License-Identifier: GPL-3.0-only
//! The duel: bottles, cards, glasses, toasts and the hostess's rules.
use crate::audio;
use crate::game::{Glass, Hands, Mode, Seat, G};
use crate::gfx::{self, Face};
use crate::menus;
use crate::ui::{self, Pointer, Tree};
use macroquad::prelude::*;
use serde_json::Value;

const BASE: [i32; 3] = [1, 2, 3];
/// The keys that together open the way to the last level.
pub const ALL_KEYS: [&str; 3] = ["KEY_SILVER", "KEY_GOLD", "KEY_AUREA_FRAGMENT"];
const ANIM: &str = "Tavern.Anim.Fam.MainGame.";

/// State that is reset every turn.
#[derive(Default)]
pub struct Turn { changes: i32, twice: bool, half: f32, bell: bool, skip: bool, kiss: bool, limit: i32, queued: Vec<(i32, i32)>, empty_next: Option<i32>, mine: Vec<usize>, hers: Vec<usize>, blessed: bool }

pub fn pick(w: &[f32]) -> Option<usize> {
    let t: f32 = w.iter().sum();
    if t <= 0.0 { return None }
    let mut r = rand::gen_range(0.0, t);
    for (i, x) in w.iter().enumerate() { r -= x; if r <= 0.0 && *x > 0.0 { return Some(i) } }
    w.iter().rposition(|x| *x > 0.0)
}
fn chance(p: f32) -> bool { rand::gen_range(0.0f32, 1.0) < p }
fn num(v: &Value) -> i32 { v.as_f64().unwrap_or(0.0) as i32 }

// ---- player stats ----
pub fn row(g: &G, k: &str) -> i32 { num(&g.db["tables"]["DT_PlayerLevelStatus"][g.s.plevel.clamp(1, 20).to_string()][k]) }
fn add_up<'a>(g: &'a G, list: &'a [String], part: &str, k: &str) -> i32 { list.iter().map(|s| num(&g.asset(s)[part][k])).sum() }
pub fn soul_bonus(g: &G, k: &str) -> i32 { add_up(g, &g.s.souls, "PassiveEffect", k) }
pub fn round_bonus(g: &G, k: &str) -> i32 { add_up(g, &g.s.now, "NextRoundEffect", k) }
pub fn hand_limit(g: &G) -> i32 { row(g, "HandLimit") + soul_bonus(g, "HandLimitBonus") }
pub fn first_hand(g: &G) -> i32 { 3 + row(g, "KnackCount") }
pub fn my_max(g: &G) -> i32 { (row(g, "AlcoholMax") + soul_bonus(g, "AlcoholMaxBonus") + round_bonus(g, "AlcoholMaxBonus") + g.s.max_bonus - g.s.drop).clamp(1, 99) }
pub fn her_max(g: &G) -> i32 { let m = num(&g.round_info()["FamAlcoholMax"]); if g.s.hard { m * 3 / 2 } else { m } }
pub fn unlocked(g: &G) -> Vec<usize> { let mut v = vec![]; for s in &g.s.souls { for d in g.asset(s)["AcquireEffect"]["UnlockDrinks"].as_array().into_iter().flatten() { if let Some(n) = d.as_str().and_then(|x| x.rsplit('_').next()).and_then(|x| x.parse().ok()) { v.push(n) } } } v }
fn rule(g: &G, id: i32) -> bool { g.s.rules.contains(&id) }
pub fn factor(g: &G) -> i32 { (if rule(g, 1) { 2 } else { 1 }) * (if rule(g, 2) { 3 } else { 1 }) }
fn coin_gain(g: &G) -> f32 { let m: f32 = g.s.now.iter().filter_map(|s| g.asset(s)["NextRoundEffect"]["CoinGainedMultiplier"].as_f64()).map(|x| x as f32).product(); m * factor(g) as f32 }

// ---- cards ----
pub fn card(g: &G, id: i32) -> &Value { g.asset(&format!("DA_SkillItemV2_{id:04}")) }
pub fn need(g: &G, id: i32, lv: usize) -> i32 {
    let v = &card(g, id)["RankRequiredAlcohol"];
    if id == 9 { return my_max(g) + num(&v[lv]).min(0) + if rule(g, 9) { 20 } else { 0 } }
    (num(&v[lv]) + round_bonus(g, "RequiredAlcoholOffset") + if rule(g, 9) { 20 } else { 0 }).max(0)
}
/// The highest rank of the card available at the current intoxication.
pub fn level_of(g: &G, id: i32) -> Option<usize> { if id > 100 { return None } (0..=g.s.rank(id).clamp(0, 3) as usize).rev().find(|l| need(g, id, *l) <= g.s.alcohol) }
pub fn face_of(g: &G, id: i32, lv: usize) -> String { let c = card(g, id); c["SkillDataMap"][0][1]["Icons"][lv].as_str().or(c["Icon"].as_str()).unwrap_or("T_CARD_I_99_Background").into() }
pub fn about(g: &G, id: i32, lv: usize) -> (String, String) {
    let s = &card(g, id)["SkillDataMap"][0][1];
    let ranks = s["RankDataMap"].as_array();
    let d = ranks.and_then(|a| a.iter().find(|r| num(&r[0]) == lv as i32).or(a.first())).map(|r| ui::tr(r[1]["SkillDescriptionMain"].as_str().unwrap_or(""))).unwrap_or_default();
    let n = ui::tr(s["SkillName"].as_str().or(card(g, id)["ItemName"].as_str()).unwrap_or(""));
    (if id > 100 { n } else { format!("{n}  {}", ui::tr(&format!("#SYS_00TRK_00_0{}", lv + 1))) }, d)
}
pub fn special_cards(g: &G) -> Vec<i32> { unlocked(g).iter().filter_map(|d| Some(match d { 50 => 8, 60 => 5, 70 => 9, 80 => 6, 90 => 4, 100 => 10, 110 => 7, _ => return None })).collect() }
fn draw_base(g: &G) -> i32 {
    let w: Vec<f32> = BASE.iter().map(|id| { let have = g.s.hand.iter().filter(|c| c.0 == *id).count() as f32; card(g, *id)["RandomDrawRate"].as_f64().unwrap_or(1.0) as f32 * if *id > 1 { 0.7f32.powf(have) } else { 1.0 } }).collect();
    BASE[pick(&w).unwrap_or(0)]
}
fn draw_any(g: &G) -> i32 { let mut pool = vec![1, 1, 2, 3]; pool.extend(special_cards(g)); pool[rand::gen_range(0, pool.len())] }
fn usable(g: &G, t: &Turn, i: usize) -> bool {
    let (id, st) = g.s.hand[i];
    id < 100 && st != -1 && level_of(g, id).is_some() && (t.limit == 0 || t.limit == id) && (!rule(g, 19) || g.s.coins >= 100 * factor(g)) && (id != 1 || g.glasses.iter().any(|x| !x.open))
}

// ---- conditions used by the scripts ----
pub fn keys_return(g: &G) -> bool { g.s.level == 3 && g.s.wins + 1 >= 3 && !g.s.has("KEY_SILVER") }
pub fn fragment_on_win(g: &G) -> bool { g.event_flags.contains("kiss") && g.s.level >= 3 && g.s.level < 5 && !g.s.has("KEY_AUREA_FRAGMENT") }
pub fn retreats(g: &G) -> bool { g.s.level == 3 && g.s.has("KEY_GOLD") && overkill(g) && !keys_return(g) }
/// Ten or more above her limit.
pub fn overkill(g: &G) -> bool { g.s.fam_alcohol - g.s.fam_max >= 10 }
pub fn advances(g: &G) -> bool { match g.s.level { 4 => g.s.wins + 1 >= 3, 5 => g.s.round >= 99, _ => false } }
pub fn sealed(g: &G) -> bool { g.event_flags.contains("final") }
pub fn win_coins(g: &mut G) {
    let over = g.s.fam_alcohol - g.s.fam_max;
    let n = (g.s.fam_alcohol + g.s.alcohol) * 2 + if over >= 10 { over * 5 } else { 0 };
    let n = (n as f32 * coin_gain(g)) as i32;
    g.coins(n.max(0)); g.se("GainCoins");
}
pub fn start_bonus(g: &mut G) {
    for s in g.s.now.clone() {
        let e = g.asset(&s)["NextRoundEffect"].clone();
        for _ in 0..num(&e["DrawSkillItemCount"]) {
            let c = e["DrawSkillItemCandidates"].as_array().cloned().unwrap_or_default();
            let w: Vec<f32> = c.iter().map(|x| x["Weight"].as_f64().unwrap_or(1.0) as f32).collect();
            if let Some(k) = pick(&w) { if let Some(id) = c[k]["SkillItem"].as_str().and_then(|x| x.rsplit('_').next()).and_then(|x| x.parse().ok()) { g.s.hand.push((id, 0)) } }
        }
    }
    show_scores(g, 0.6);
}

// ---- scene setup ----
pub fn show_scores(g: &mut G, d: f32) { let v = [g.s.fam_alcohol as f32, g.s.fam_max as f32, g.s.alcohol as f32, my_max(g) as f32]; for (t, x) in g.score.iter_mut().zip(v) { if (t.b - x).abs() > 0.01 { t.go(x, d) } } }
/// Seats the player in front of the hostess with an empty table.
pub fn scene(g: &mut G) {
    g.seated = true; g.control = false; g.spots = false; g.fam_in = false;
    g.off.go(Vec3::ZERO, 0.0); g.rot.go(Vec3::ZERO, 0.0); g.sit(Seat::Bottles, 0.0); g.focus.go(0.0, 0.0); g.aim = None;
    g.lights("duel");
    g.glasses.clear(); g.shelf_drinks.clear(); g.shelf.go(1.0, 0.0); g.board.go(1.0, 0.0);
    g.hands = Hands::default(); g.drunk_on = false; g.screen = None; g.screen_img = None;
    g.fam_side = None;
    g.play_fam(&format!("{ANIM}Idle"), Some("-"));
}
/// Updates the state when the player returns to the table after exploring.
pub fn leave_search(g: &mut G) {
    // a run continued from the menu starts again here, with everything collected
    if g.s.stage == "search" { g.s.store(); g.s.mark("before") }
    let keys = |g: &G, k: &str| g.s.has(k);
    let up = match g.s.level { 1 => keys(g, "KEY_SILVER"), 2 => keys(g, "KEY_GOLD"), 3 => keys(g, "KEY_AUREA_FRAGMENT") && g.s.wins >= 3 && g.s.approve, _ => false };
    g.s.advanced = false;
    if up {
        g.s.level += 1; g.s.round = 1; g.s.wins = 0; g.s.advanced = true; g.s.approve = false;
        if g.s.level == 3 { g.s.keys.retain(|k| k != "KEY_SILVER" && k != "KEY_GOLD") }
    }
    g.s.now = std::mem::take(&mut g.s.next);
    g.s.head_start = g.s.bar_drink as i32;
    g.s.bar_drink = false;
    g.s.lp = row(g, "LP").min(g.s.lp.max(0));
}
fn music(g: &mut G) {
    let v = g.asset(&format!("DA_GameLevel_0{}", g.s.level))["BattleBGMByAlcohol"].clone();
    let n = v.as_array().into_iter().flatten().filter(|x| num(&x["MinAlcohol"]) <= g.s.fam_alcohol).last().and_then(|x| x["Sound"].as_str()).unwrap_or("").to_string();
    if !n.is_empty() && audio::bgm_name() != n { audio::bgm(&n, 1.0, 1.0, true); audio::bgm_volume(1.0, 0.3) }
}
fn drunk(g: &mut G) {
    let (a, m) = (g.s.alcohol as f32, my_max(g).max(1) as f32);
    let k = a / m;
    let l = if k > 0.6 { 2.0 } else if k > 0.2 { 1.0 } else { 0.0 };
    g.drunk_on = a > 0.0 && g.m.effects; g.drunk.go(l, 0.8);
}
fn begin(g: &mut G) {
    let s = &mut g.s;
    s.mid = false; s.kiss = false; s.turn = 1; s.alcohol = s.head_start; s.fam_alcohol = s.head_start; s.head_start = 0; s.drop = 0; s.cool = 0; s.gauge = 0; s.rules.clear(); s.hand.clear(); s.max_bonus = 0; s.stage = "duel".into();
    g.s.fam_max = her_max(g);
    for f in ["kiss", "final", "trip", "guide", "keys_hidden"] { g.event_flags.remove(f); }
    for _ in 0..first_hand(g) { let c = draw_base(g); g.s.hand.push((c, 0)) }
    show_scores(g, 0.0);
    drunk(g);
}
pub fn over(g: &G) -> bool { g.changed || g.quit }

// ---- duel loop ----
pub async fn run(g: &mut G) {
    g.changed = false; g.resumed = false;
    if g.s.mid && g.s.stage == "duel" { back(g).await } else { start(g).await }
    if over(g) { return }
    loop {
                let mut t = Turn::default();
        turn(g, &mut t).await;
        if over(g) { return }
        g.s.turn += 1;
    }
}
/// Resumes a duel from an older save, which could be made mid-duel.
async fn back(g: &mut G) {
    if g.s.kiss { g.event_flags.insert("kiss".into()); }
    show_scores(g, 0.0); drunk(g); g.focus.go(1.0, 0.0);
    g.toast = 0.0; g.coin_ui = true; g.hud = true;
    audio::stop_kind(audio::Kind::Bgm, 0.6);
    music(g);
    g.board.go(0.0, 0.5);
    if g.black.b > 0.5 { g.black.go(0.0, 0.8) }
    g.wait(0.8).await;
}
async fn start(g: &mut G) {
    let again = g.s.retry;
    begin(g);
    // no save here: leaving a match returns to the exploration before it
    if !again { g.s.mark("duel") }
    g.coin_ui = true; g.hud = true;
    audio::stop_kind(audio::Kind::Bgm, 0.6);
    music(g);
    if g.black.b > 0.5 { g.black.go(0.0, 1.0) }
    g.se("RoundStart");
    g.run("CS_Battle_Start").await;
    g.s.retry = false; g.s.advanced = false;
    if over(g) { return }
    g.board.go(0.0, 0.6); g.hud = true; g.coin_ui = true;
    if g.black.b > 0.5 { g.black.go(0.0, 0.5) }
    menus::help_once(g, "HELP_000").await;
}
async fn turn(g: &mut G, t: &mut Turn) {
    idle(g); music(g);
    if rule(g, 12) { let v: Vec<i32> = g.s.hand.iter().map(|c| c.0).filter(|c| *c < 100).collect(); t.limit = if v.is_empty() { 1 } else { v[rand::gen_range(0, v.len())] } }
    if rule(g, 18) { for c in &mut g.s.hand { if c.0 < 100 && rand::gen_range(0, 2) == 0 { c.1 = -1 } } }
    if rule(g, 16) { let n = g.s.hand.len(); for i in (1..n).rev() { let j = rand::gen_range(0, i + 1); g.s.hand.swap(i, j) } for c in &mut g.s.hand { if c.0 < 100 && c.1 == 0 { c.1 = -2 } } }
    let set = bottles_phase(g, t).await; if over(g) { return }
    serve(g, &set).await; if over(g) { return }
    cards_phase(g, t).await; if over(g) { return }
    glasses_phase(g, t).await; if over(g) { return }
    if cheers(g, t).await || over(g) { return }
    draw_phase(g, t).await; if over(g) { return }
    rule_phase(g).await;
}
fn idle(g: &mut G) { let n = g.choose(&format!("{ANIM}Idle")); g.play_fam(&n, Some("-")); }

// ---- bottles ----
fn strong(g: &G, id: usize) -> bool { g.drink_alcohol(id) >= 4 }
pub fn mix(g: &G) -> Vec<usize> {
    let (s, w) = [(1, 2), (2, 1), (0, 3), (3, 0)][pick(&[45.0, 45.0, 5.0, 5.0]).unwrap_or(0)];
    let mut v: Vec<usize> = std::iter::repeat(20).take(s).chain(std::iter::repeat(10).take(w)).collect();
    if rule(g, 11) { return shuffled(v.iter().map(|d| if *d == 20 { 40 } else { 30 }).collect()) }
    let own = unlocked(g);
    let rate = |d: usize| -> f32 { let name = format!("DA_Drink_{d:04}"); let mut r = 10.0; for s in &g.s.now { for b in g.asset(s)["NextRoundEffect"]["SpecialDrinkRateBoosts"].as_array().into_iter().flatten() { if b["Drink"] == name.as_str() { r *= b["RateMultiplier"].as_f64().unwrap_or(1.0) as f32 } } } r * if rule(g, 5) { 2.0 } else { 1.0 } };
    for d in v.iter_mut() {
        let sum: f32 = own.iter().map(|x| rate(*x)).sum();
        let cap = if rule(g, 5) { 100.0 } else { 40.0 };
        if own.is_empty() || !chance(sum.min(cap) / 100.0) { continue }
        let side = chance(0.5);
        let mut c: Vec<usize> = own.iter().copied().filter(|x| strong(g, *x) == side).collect();
        if c.is_empty() { c = own.clone() }
        if let Some(k) = pick(&c.iter().map(|x| rate(*x)).collect::<Vec<_>>()) { *d = c[k] }
    }
    if rule(g, 3) { for d in v.iter_mut() { if !strong(g, *d) && chance(0.3) { *d = 30 } } }
    if rule(g, 4) { for d in v.iter_mut() { if strong(g, *d) && chance(0.2) { *d = 40 } } if !v.contains(&40) { let k = v.iter().position(|d| *d == 10).unwrap_or(0); v[k] = 40 } }
    if rule(g, 6) { for d in v.iter_mut() { if *d == 20 { *d = 120 } } }
    if rule(g, 8) { for d in v.iter_mut() { if g.drink_alcohol(*d) < 5 { *d = if chance(0.2) { 40 } else { 20 } } } }
    shuffled(v)
}
fn shuffled<T>(mut v: Vec<T>) -> Vec<T> { for i in (1..v.len()).rev() { let j = rand::gen_range(0, i + 1); v.swap(i, j) } v }
/// Points, special bonus, multiplier and coins for a set of bottles.
pub fn bonus(g: &G, set: &[usize]) -> (i32, i32, f32, i32) {
    let base: i32 = set.iter().map(|d| g.drink_alcohol(*d) * factor(g)).sum();
    let sp = set.iter().filter(|d| **d >= 50 && **d != 120).count() as i32;
    let s = set.iter().filter(|d| strong(g, **d)).count();
    let same = if s == set.len() || s == 0 { 2.0 } else { 1.5 };
    (base, sp, same, (((base + sp * 5) as f32 * same) as i32 as f32 * coin_gain(g)).max(0.0) as i32)
}
async fn bottles_phase(g: &mut G, t: &mut Turn) -> Vec<usize> {
    let free = 1 + soul_bonus(g, "FreeChangeCountBonus") + round_bonus(g, "FreeChangeCountBonus");
    let base = { let r = num(&g.round_info()["RerollCostBaseOverride"]); if r > 0 { r } else { num(&g.asset(&format!("DA_GameLevel_0{}", g.s.level))["RerollCostBase"]).max(10) } };
    let mut first = true;
    let mut hands: Option<Choice> = None;
    g.sit(Seat::Bottles, 0.5);
    loop {
        let mut set = mix(g);
        set.sort_by_key(|d| -g.drink_alcohol(*d));
        for d in &set { gfx::preload(g.drink(*d)["Icon"].as_str().unwrap_or("")) }
        g.shelf_drinks = set.clone();
        g.shelf.go(0.0, 0.25);
        g.se("RackDown");
        if set.iter().any(|d| *d >= 40) { g.se("SpecialBottleApper"); }
        stay(g, &mut hands, 0.4).await;
        g.se("JudgeBottleSlotin");
        stay(g, &mut hands, 0.15).await;
        if first { menus::help_once(g, "HELP_010").await; g.side("CS_Battle_Bottle_Wait_Select") }
        if over(g) { return set }
        first = false;
        let cost = ((t.changes + 1 - free).max(0) * base * factor(g)).max(0);
        let b = bonus(g, &set);
        let mut info = Tree::new("WB_MainGame_DrinkDeckBonus");
        info.text("TextBlock_Basic", &format!("{} : {}", ui::tr("#SYS_05BTN_ING_011"), b.0));
        info.text("TextBlock_Special", &if b.1 > 0 { format!("{} : {}", ui::tr("#SYS_05BTN_ING_013"), b.1 * 5) } else { String::new() });
        info.text("TextBlock_SameAlcohol", &format!("{} : × {}", ui::tr("#SYS_05BTN_ING_012"), b.2));
        info.text("TextBlock_CoinBonus", &format!("+ {}", b.3));
        let l = ui::tr("#SYS_05BTN_ING_000");
        let r = ui::tr("#SYS_05BTN_ING_001");
        let ok = cost <= g.s.coins;
        let c = hands.get_or_insert_with(|| Choice { quick: true, ..Choice::new(&l, Some(cost), &r, None, ok, true) });
        c.price(cost, ok);
        let yes = c.pick(g, &mut |g, d| { let p = g.input.p; g.point_at(d, p, true); info.draw(d, p); if info.clicked("HelpButton") { g.ask = Some("HELP_010".into()) } }).await;
        if over(g) { return set }
        g.shelf.go(1.0, 0.25);
        if yes {
            g.side("CS_Battle_Bottle_Confirm");
            g.coins(b.3); g.se("ChallengeBonus"); g.se("GainCoins");
            g.point = None;
            g.wait(0.5).await;
            g.deck = std::mem::take(&mut g.shelf_drinks);
            return set;
        }
        g.point = None;
        t.changes += 1;
        if cost > 0 { g.coins(-cost); g.se("LoseCoins"); }
        g.side("CS_Battle_Bottle_Cancel");
        stay(g, &mut hands, 0.5).await;
    }
}
/// Name of the ribbon image behind a hand's label, one or two lines high; each has two variants.
pub fn ribbon(lines: usize, cut: usize, hot: bool) -> String { format!("Tavern_GUI_06_HandUI_OK-Cancel-0{}_{lines}W_Dup_{cut}", if hot { "2_Focus_Hand_focus_obi" } else { "1_normal_Hand_normal_obi" }) }
/// Frames of the left hand's gesture, during which no button answers.
const SHAKE: f32 = 32.0 / 24.0;
/// The yes/no choice with two hands.
pub struct Choice { t: Tree, up: [f32; 2], s: f32, hot: String, done: usize, at: f32, left_ok: bool, /// the left button answers at once and the hands stay on screen
    pub quick: bool, /// the left button makes no sound
    pub mute: bool, busy: Option<f32> }
impl Choice {
    pub fn new(left: &str, lcost: Option<i32>, right: &str, rcost: Option<i32>, left_ok: bool, check: bool) -> Choice {
        let mut t = Tree::new("WB_Choise");
        for (side, s, cost) in [("Left", left, lcost), ("Right", right, rcost)] {
            let k = (cost.is_some()) as usize;
            t.n(&format!("WidgetSwitcher_Image_{side}")).idx = k; t.n(&format!("WidgetSwitcher_Text_{side}")).idx = k;
            t.text(&format!("TextBox_{side}"), s);
            t.text(&format!("TextBox_UseCoin_{side}_00"), s); t.text(&format!("TextBox_UseCoin_{side}_01"), &cost.unwrap_or(0).to_string());
        }
        t.n("Root_Hand_Left").off = !left_ok;
        t.n("HandCheckButton").show(check);
        Choice { t, up: [0.0; 2], s: 0.0, hot: String::new(), done: 0, at: 0.0, left_ok, quick: false, mute: false, busy: None }
    }
    /// Changes the price of the left button and whether it can be paid.
    pub fn price(&mut self, cost: i32, ok: bool) { self.left_ok = ok; self.t.n("Root_Hand_Left").off = !ok; self.t.text("TextBox_UseCoin_Left_01", &cost.to_string()); }
    /// One frame; the answer, once there is one: false = left, true = right.
    async fn step(&mut self, g: &mut G, live: bool, more: &mut dyn FnMut(&mut G, Rect)) -> Option<bool> {
        // the hovered hand moves up and its ribbon turns pink
        let glide = |x: f32| x * x * (3.0 - 2.0 * x);
        let (s, at, done) = (self.s, self.at, self.done);
        let t = &mut self.t;
        let come = 400.0 * (1.0 - glide((s * 2.0).min(1.0)));
        for (i, side) in ["Left", "Right"].iter().enumerate() {
            let hot = done == 0 && self.busy.is_none() && t.on(&format!("NavButton{side}")) || done == i + 1 || i == 0 && self.busy.is_some_and(|b| b < 0.65);
            self.up[i] = (self.up[i] + g.dt * if hot { 4.0 } else { -4.0 }).clamp(0.0, 1.0);
            let (y, me) = (come - 60.0 * glide(self.up[i]), done == i + 1);
            let go = if me { glide(((at - 0.2) / if i == 0 { 0.25 } else { 0.35 }).clamp(0.0, 1.0)) } else { 0.0 };
            // staying on screen, the left hand only sways a little
            let sway = match self.busy { Some(b) if i == 0 && b < 0.65 => { let k = [(0.0, 0.0), (0.2, -10.0), (0.4, 5.0), (0.65, 0.0)]; k.windows(2).find(|w| b <= w[1].0).map(|w| w[0].1 + (w[1].1 - w[0].1) * glide((b - w[0].0) / (w[1].0 - w[0].0))).unwrap_or(0.0) } _ => 0.0 };
            let h = t.n(["Hand_L", "Hand_R"][i]); h.rt[0] = [-600.0, 800.0][i] * go + sway; h.rt[1] = y - 100.0 * go;
            t.n(&format!("Root_Hand_{side}")).rt[1] = y + if me { 500.0 * (at / 0.15).min(1.0) } else { 0.0 };
            for w in 1..3 { let k = (w + i) % 2; t.n(&format!("Obi_{side}_{w}W")).image(&ribbon(w, k, hot)) }
            t.n(&format!("TextBox_UseCoin_{side}_01")).col = Some(if hot { [0.0097, 0.007, 0.0097, 1.0] } else { [1.0, 0.0, 0.1022, 1.0] });
        }
        for (n, side) in [("Hand_L", 1), ("Hand_R", 2)] {
            let (anim, fr) = if done == side { if side == 1 { ("T2DArray_Choise_No", (at * 24.0) as usize) } else { ("T2DArray_Choise_Yes", (at * 24.0) as usize) } } else if let (1, Some(b)) = (side, self.busy) { ("T2DArray_Choise_No", (b * 24.0) as usize) } else { ("T2DArray_Choise_Wait", (s * 24.0) as usize % 24) };
            let max = match anim { "T2DArray_Choise_No" => 40, "T2DArray_Choise_Yes" => 23, _ => 23 };
            let tx = gfx::tex_at(&g.layer(anim, fr.min(max)));
            let a = if done != 0 && done != side { (1.0 - at * 4.0).max(0.0) } else { 1.0 };
            if let Some(h) = t.n(n).find_mut("Image") { if let Some((x, q)) = tx { h.tex = Some(x); h.part = q } else { h.tex = None } h.op = a }
        }
        if done != 0 { for n in ["HandCheckButton", if done == 1 { "Root_Hand_Right" } else { "Root_Hand_Left" }] { t.n(n).op = (1.0 - at * 5.0).max(0.0) } } else { t.alpha = (s * 4.0).min(1.0); t.n("Root_Hand_Right").op = if self.busy.is_some() { 0.7 } else { 1.0 } }
        let open = done == 0 && live && self.busy.is_none();
        g.paint(&mut |g, d| { more(g, d); let p = if open { g.input.p } else { Pointer::default() }; t.draw(d, p) }).await;
        self.s += g.dt;
        if let Some(b) = &mut self.busy { *b += g.dt; if *b >= SHAKE { self.busy = None } }
        if over(g) { return Some(true) }
        if done != 0 { self.at += g.dt; if self.at > if done == 1 { 0.75 } else { 0.7 } { return Some(done == 2) } return None }
        if !live { return None }
        if self.t.hot != self.hot { self.hot = self.t.hot.clone(); if self.hot.contains("NavButton") { g.se("FocusHand"); } }
        if menus::poll(g).await { return over(g).then_some(true) }
        if self.s < 0.35 || !open { return None }
        if self.t.clicked("HandCheckButton") { g.se("OpenInfoPanel"); menus::hand_check(g).await; return None }
        let key = (is_key_pressed(KeyCode::Left), is_key_pressed(KeyCode::Right));
        g.event_flags.remove("menu_tap");
        if self.t.clicked("NavButtonRight") || key.1 { self.done = 2; g.se("ClickRightHand2"); }
        else if self.t.clicked("NavButtonLeft") || key.0 {
            if !self.left_ok { g.se("KnackCardError"); return None }
            if !self.mute { g.se("ClickLeftHand2"); }
            if self.quick { self.busy = Some(0.0); return Some(false) }
            self.done = 1;
        }
        None
    }
    pub async fn pick(&mut self, g: &mut G, more: &mut dyn FnMut(&mut G, Rect)) -> bool { loop { if let Some(v) = self.step(g, true, more).await { return v } } }
    /// Keeps the hands on screen for a while without asking anything.
    pub async fn hold(&mut self, g: &mut G, sec: f32) { let mut t = 0.0; while t < sec && !g.skip { if self.step(g, false, &mut |_, _| {}).await.is_some() { return } t += g.dt } }
}
/// Asks once with the two hands: false = left, true = right.
pub async fn hands_choice(g: &mut G, left: &str, lcost: Option<i32>, right: &str, rcost: Option<i32>, left_ok: bool, check: bool, more: &mut dyn FnMut(&mut G, Rect)) -> bool { Choice::new(left, lcost, right, rcost, left_ok, check).pick(g, more).await }
/// Waits, with the hands on screen when there are any.
async fn stay(g: &mut G, c: &mut Option<Choice>, sec: f32) { match c { Some(c) => c.hold(g, sec).await, None => g.wait(sec).await } }
async fn serve(g: &mut G, set: &[usize]) {
    g.sit(Seat::Glasses, 0.5);
    let order = shuffled(set.to_vec());
    g.glasses.clear();
    let l = g.play_fam(&format!("{ANIM}Shuffle"), None);
    for (i, d) in order.iter().enumerate() {
        let a = (g.drink_alcohol(*d) * factor(g)).clamp(-99, 99);
        g.glasses.push(Glass { drink: *d, x: 0.0, to: (i as f32 - 1.0) * 26.0, label: String::new(), open: false, by: 0, t: 0.0, gone: 0.0, held: 0.0, id: i, alcohol: Some(a) });
        g.se("PutGlass");
        g.wait(0.16).await;
    }
    g.wait((0.8f32).max(l.min(1.6)) - 0.48).await;
    idle(g);
}

// ---- cards ----
pub fn card_spot(n: usize, i: usize, d: Rect) -> (Vec2, f32) {
    let gap = (225.0f32 * 0.93).min(1180.0 / n.max(1) as f32);
    let o = i as f32 - (n as f32 - 1.0) / 2.0;
    (vec2(d.w / 2.0 - 60.0 + o * gap, d.h - 335.0 + o * o * 7.0), o * 0.035)
}
fn put_card(name: &str, c: Vec2, r: f32, k: f32, col: Color) { if let Some(t) = gfx::tex(name) { draw_texture_ex(&t, c.x - 112.5 * k, c.y - 200.0 * k, col, DrawTextureParams { dest_size: Some(vec2(225.0 * k, 400.0 * k)), rotation: r, ..Default::default() }) } }
/// Seconds a discarded card takes to burn, and seconds the last flames stay after it.
const BURN: f32 = 0.55;
const BURN_REST: f32 = 0.4;
/// The hand while the card `at` burns, `s` seconds after the start.
fn draw_hand_burning(g: &G, d: Rect, at: usize, s: f32) {
    let n = g.s.hand.len();
    for i in (0..n).filter(|i| *i != at) {
        let (id, st) = g.s.hand[i];
        let (c, r) = card_spot(n, i, d);
        put_card(&if st == -2 { "T_CARD_I_99_Background".into() } else { face_of(g, id, level_of(g, id).unwrap_or(g.s.rank(id) as usize)) }, c, r, 1.0, WHITE);
    }
    let (id, _) = g.s.hand[at];
    let (c, r) = card_spot(n, at, d);
    gfx::burn(&face_of(g, id, level_of(g, id).unwrap_or(g.s.rank(id) as usize)), c - vec2(0.0, 50.0), r, s / BURN, s, at as f32 * 0.37 + n as f32 * 0.13);
}
/// Draws the hand of cards along the bottom of the screen; returns the card under `p`.
pub fn draw_hand(g: &G, t: Option<&Turn>, d: Rect, sel: Option<usize>, p: Vec2, rise: f32) -> Option<usize> {
    let n = g.s.hand.len();
    let mut hit = None;
    let mut order: Vec<usize> = (0..n).collect();
    if let Some(s) = sel { order.retain(|i| *i != s); order.push(s) }
    thread_local! { static LIFT: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(vec![]) }; }
    let lift = LIFT.with(|l| { let mut l = l.borrow_mut(); l.resize(n, 0.0); for (i, x) in l.iter_mut().enumerate() { *x = (*x + g.real * if sel == Some(i) { 4.0 } else { -4.0 }).clamp(0.0, 1.0) } l.clone() });
    for i in order {
        let (id, st) = g.s.hand[i];
        let (mut c, r) = card_spot(n, i, d);
        let up = 50.0 * lift[i] * lift[i] * (3.0 - 2.0 * lift[i]);
        c.y += rise * 520.0 - up;
        let ok = t.map(|t| usable(g, t, i)).unwrap_or(true);
        let lv = level_of(g, id).unwrap_or(g.s.rank(id) as usize);
        let name = if st == -2 { "T_CARD_I_99_Background".to_string() } else { face_of(g, id, lv) };
        let b = if ok { 1.0 } else { 0.5 };
        put_card(&name, c, r, 1.0, Color::new(b, b, b, 1.0));
        if st == -1 { gfx::text("X", c.x - 40.0, c.y - 90.0, Face::Heading, 120.0, Color::new(1.0, 0.05, 0.3, 0.95), Some((4.0, BLACK))) }
        if (p.x - c.x).abs() < 108.0 && p.y > c.y - 195.0 && p.y < c.y + 195.0 + up { hit = Some(i) }
    }
    hit
}
fn card_text(g: &G, t: &Turn, i: usize, w: &mut Tree, at: &str) {
    let (id, st) = g.s.hand[i];
    let lv = level_of(g, id);
    let (n, d) = if st == -2 { ("?".into(), String::new()) } else { about(g, id, lv.unwrap_or(0)) };
    let q = |s: &str| format!("{at}/{s}");
    w.text(&q("Text_Type"), &ui::tr("#SYS_05BTN_ING_020"));
    w.text(&q("Text_Heading"), &n); w.text(&q("00_Text_Main"), &d);
    let ok = usable(g, t, i);
    w.n(&q("WidgetSwitcher_Bottom")).idx = if ok || lv.is_none() && id < 100 { 0 } else { 1 };
    w.text(&q("00_Text_NeedValue_01"), &if id < 100 && st != -2 { format!("  {}", need(g, id, lv.unwrap_or(0))) } else { "  -".into() });
    w.n(&q("00_Text_NeedValue_01")).col = Some(if ok { [1.0; 4] } else { [1.0, 0.05, 0.1, 1.0] });
    w.n(&q("HorizontalBox_KnackCost")).show(rule(g, 19) && id < 100); w.text(&q("Text_KnackCost"), &(100 * factor(g)).to_string());
    w.n(&q("HelpButton_FamKnack")).show(false); w.n(&q("HelpButton_DrunkKnack")).show(false);
}
/// Look at the table: the bottles of this turn beside the glasses, whose names appear on the back of the scoreboard.
async fn status_check(g: &mut G) {
    let was = (g.hud, g.coin_ui, g.off.b, g.eye.b, g.tip.b, g.fov.b);
    g.hud = false; g.coin_ui = false; g.aim = None; g.point = None;
    g.se("OpenInfoPanel"); g.se("RackDown");
    g.sit(Seat::Bottles, 0.3); g.off.go(vec3(0.0, 0.0, 0.0), 0.3);
    g.shelf_x = -65.0; g.shelf_drinks = g.deck.clone(); g.shelf.go(0.0, 0.25);
    let mut w = Tree::new("WB_MainGame_StatusCheck");
    w.n("BackGuideGlyph").show(false);
    let (mut s, mut hot) = (0.0f32, String::new());
    loop {
        w.alpha = (s * 5.0).min(1.0);
        let m = &mut w;
        g.paint(&mut |g, d| { let p = g.input.p; g.point_at(d, p, true); m.draw(d, p) }).await;
        s += g.dt;
        if over(g) { break }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if s > 0.3 && (w.clicked("BackButton") || g.input.back) { g.input.back = false; g.se("CancelSelected"); break }
    }
    g.point = None;
    g.off.go(was.2, 0.3); g.eye.go(was.3, 0.3); g.tip.go(was.4, 0.3); g.fov.go(was.5, 0.3); g.shelf.go(1.0, 0.25);
    (g.hud, g.coin_ui) = (was.0, was.1);
    g.wait(0.3).await;
    g.shelf_x = 0.0; g.shelf_drinks.clear();
}
async fn cards_phase(g: &mut G, t: &mut Turn) {
    if g.s.hand.is_empty() { return }
    g.sit(Seat::Cards, 0.5);
    g.run("CS_Battle_Knack_Wait_Select").await;
    if over(g) { return }
    menus::help_once(g, "HELP_020").await;
    let mut w = Tree::new("WB_MainGame_BeforeStart_V2");
    for n in ["WidgetSwitcher", "WB_MainGame_DialogueText", "KnackTaxCoin", "DiscardMessageBox"] { w.n(n).show(false) }
    w.text("TextBox_Right", &ui::tr("#SYS_05BTN_ING_030"));
    let mut sel: Option<usize> = None;
    let mut s = 0.0f32;
    let mut force = false;
    let (mut up, mut was) = (0.0f32, false);
    while !force && !over(g) {
        if g.s.hand.is_empty() || g.glasses.is_empty() { break }
        if sel.is_some_and(|i| i >= g.s.hand.len()) { sel = None }
        let hand = gfx::tex_at(&g.layer("T2DArray_Choise_Wait", (g.t * 24.0) as usize % 24));
        if let Some(h) = w.n("Hand_R").find_mut("Image") { if let Some((x, q)) = hand { h.tex = Some(x); h.part = q } }
        let hot = w.on("WB_ChoiseHandItem_Right");
        up = (up + g.dt * if hot { 4.0 } else { -4.0 }).clamp(0.0, 1.0);
        let y = 400.0 * (1.0 - (s * 2.0).min(1.0)).powi(2) - 60.0 * up * up * (3.0 - 2.0 * up);
        w.n("Hand_R").rt[1] = y; w.n("Root_Hand_text_Right").rt[1] = y;
        w.n("Obi_Right_1W").image(&ribbon(1, 0, hot));
        if hot != was { was = hot; if hot { g.se("FocusHand"); } }
        w.n("WB_CommonDialogue").show(sel.is_some());
        if let Some(i) = sel { card_text(g, t, i, &mut w, "WB_CommonDialogue") }
        w.alpha = (s * 4.0).min(1.0);
        let (m, tt) = (&mut w, &*t);
        let mut hit = None;
        g.framed = true;
        g.paint(&mut |g, d| { let p = g.input.p; hit = draw_hand(g, Some(tt), d, sel, p.pos, (1.0 - s * 3.0).max(0.0).powi(2)); m.draw(d, p); }).await;
        s += g.dt;
        if over(g) { return }
        if menus::poll(g).await { continue }
        if s < 0.35 { continue }
        if w.clicked("GameMenuOpenButton") { menus::game_menu(g).await; continue }
        if w.clicked("StatusCheckButton") && hit.is_none() { status_check(g).await; s = 0.0; continue }
        // Button hit areas belong to the last drawn frame, so check them before handling this frame's tap.
        if w.clicked("NavButton") && hit.is_none() { g.se("ClickRightHand2"); break }
        let tap = g.input.p.released && (g.input.p.pos - g.input.p.start).length() < 60.0;
        let over_dialog = sel.is_some() && w.rect_of("WB_CommonDialogue").contains(g.input.p.pos);
        if g.input.p.hover && !g.input.p.down && !over_dialog { if let Some(h) = hit { if sel != Some(h) { sel = Some(h); g.se("FocusButton"); } } }
        let mut use_it = None;
        if tap {
            if over_dialog && hit.is_none() { use_it = sel }
            else if let Some(h) = hit { if sel == Some(h) { use_it = Some(h) } else { sel = Some(h); g.se("FocusButton"); } }
        }
        if is_key_pressed(KeyCode::Enter) { use_it = sel }
        if is_key_pressed(KeyCode::Right) { sel = Some(sel.map(|x| (x + 1) % g.s.hand.len()).unwrap_or(0)) }
        if is_key_pressed(KeyCode::Left) { break }
        if let Some(i) = use_it {
            if !usable(g, t, i) { g.se("KnackCardError"); continue }
            force = play_card(g, t, i).await;
            sel = None;
            s = 0.0;
        }
    }
    g.sit(Seat::Glasses, 0.5);
    g.run("CS_Battle_Knack_Select_End").await;
}
fn raise(g: &mut G, i: usize) -> usize { g.point = None; g.se("SelectGlass"); g.glasses[i].held = 0.001; i }
fn take(g: &mut G, i: usize, by: u8) { let x = &mut g.glasses[i]; x.by = by; if x.gone == 0.0 { x.gone = 0.001 } }
/// Lets the player pick a glass. None = cancelled.
pub async fn choose_glass(g: &mut G, only_closed: bool, back: bool) -> Option<usize> {
    let mut guide = Tree::new("WB_MainGame_SelectGlassGuide");
    guide.n("Overlay_Root").op = 1.0;
    let mut b = Tree::new("WB_Common_KnackCancelButton");
    let mut look = Tree::new("WB_MainGame_StatusCheckButton");
    let (mut hot, mut s) = (None, 0.0f32);
    let mut kb: Option<usize> = None;
    loop {
        g.aim = hot.or(kb);
        let mut spots = vec![];
        {
            let (gd, bt, lk) = (&mut guide, &mut b, &mut look);
            lk.alpha = (s * 4.0).min(1.0);
            g.paint(&mut |g, d| {
                for (i, x) in g.glasses.iter().enumerate() { if x.gone > 0.0 || only_closed && x.open { continue } if let (Some(a), Some(z)) = (g.cam.project(vec3(x.x - 10.0, -140.0, 152.0), d.w / d.h), g.cam.project(vec3(x.x + 10.0, -140.0, 119.0), d.w / d.h)) { spots.push((i, Rect::new(a.x * d.w, a.y * d.h, (z.x - a.x) * d.w, (z.y - a.y) * d.h))) } }
                gd.draw(Rect::new(d.w / 2.0 - 335.0, d.h - 190.0, 670.0, 90.0), Pointer::default());
                if back { let p = g.input.p; bt.draw(Rect::new(d.w - 410.0, d.h - 230.0, 220.0, 60.0), p) }
                else if !g.deck.is_empty() && g.glasses.iter().all(|x| x.label.is_empty()) { let p = g.input.p; g.point_at(d, p, false); lk.draw(Rect::new(d.w - 360.0, 572.0, 440.0, 86.0), p) }
            }).await;
        }
        s += g.dt;
        g.aim = None;
        if over(g) { return None }
        if spots.is_empty() { return None }
        if back && (b.clicked("SkipButton") || g.input.back) { g.input.back = false; g.se("CancelSelected"); return None }
        if menus::poll(g).await { continue }
        if !back && look.clicked("OpenButton") { status_check(g).await; s = 0.0; look.click.clear(); continue }
        let at = spots.iter().find(|q| q.1.contains(g.input.p.pos)).map(|q| q.0);
        let now = if g.input.p.hover || g.input.p.down { at } else { None };
        if now != hot { if now.is_some() { g.se("FocusGlass"); } hot = now }
        for (k, step) in [(KeyCode::Right, 1usize), (KeyCode::Left, spots.len() - 1)] { if is_key_pressed(k) { let c = kb.and_then(|x| spots.iter().position(|q| q.0 == x)).map(|c| (c + step) % spots.len()).unwrap_or(0); kb = Some(spots[c].0); g.se("FocusGlass"); } }
        if s > 0.3 { if g.input.p.released { if let Some(i) = at { return Some(raise(g, i)) } } if is_key_pressed(KeyCode::Enter) { if let Some(i) = kb { return Some(raise(g, i)) } } }
    }
}
async fn play_card(g: &mut G, t: &mut Turn, i: usize) -> bool {
    let id = g.s.hand[i].0;
    let Some(lv) = level_of(g, id) else { return false };
    let mut target = None;
    if matches!(id, 1 | 4 | 6 | 8) {
        g.sit(Seat::Glasses, 0.5);
        g.off.go(vec3(20.0, 0.0, -20.0), 0.5);
        target = choose_glass(g, id == 1, true).await;
        g.off.go(vec3(20.0, 0.0, 0.0), 0.5);
        g.sit(Seat::Cards, 0.5);
        if over(g) || target.is_none() { return false }
    }
    if rule(g, 19) { g.coins(-100 * factor(g)); g.se("LoseCoins"); }
    g.s.hand.remove(i);
    g.se("TakeKnackCard");
    let a = card(g, id)["SkillDataMap"][0][1].clone();
    let movie = a["SkillVideo"].as_str().unwrap_or("").trim_end_matches('_').to_string();
    let args = [("KnackRank", lv as i64), ("KnackLevel", lv as i64)];
    if !movie.is_empty() { menus::skill_movie(g, &movie, a["SkillScript"].as_str().unwrap_or(""), &args).await }
    if over(g) { return true }
    let k = target.unwrap_or(0);
    for x in &mut g.glasses { x.held = 0.0 }
    match id {
        1 => {
            let p = [0.0, 0.3, 0.6, 0.9][lv];
            g.glasses[k].open = true;
            g.screen_flip = Some(("PF_KNACKEFFECT_FIRE_A".into(), 0.0, 60.0, false));
            if chance(p) { let o: Vec<usize> = (0..g.glasses.len()).filter(|j| !g.glasses[*j].open && g.glasses[*j].gone == 0.0).collect(); if !o.is_empty() { let j = o[rand::gen_range(0, o.len())]; g.wait(0.4).await; g.glasses[j].open = true; g.se("SelectGlass"); } }
        }
        2 => { t.twice = true; t.half = [0.0, 0.1, 0.25, 0.5][lv] }
        3 => { let n = if lv == 3 { 10 } else { 8 }; g.s.alcohol = (g.s.alcohol - n).max(0); g.s.drop += [3, 2, 1, 1][lv]; g.s.cool += 1; show_scores(g, 0.6); g.se("StatUp"); drunk(g) }
        4 => { let m = [2, 3, 4, 5][lv]; if let Some(a) = &mut g.glasses[k].alcohol { *a = (*a * m).clamp(-99, 99) } g.glasses[k].open = true; g.screen_flip = Some(("PF_KNACKEFFECT_THUNDER_A".into(), 0.0, 90.0, false)); t.blessed = true }
        5 => { t.bell = chance([0.5, 0.7, 0.9, 1.0][lv]); if t.bell { g.screen_flip = Some(("PF_KNACKEFFECT_CONFUSE_A".into(), 0.0, 70.0, false)) } }
        6 => {
            g.screen_flip = Some(("PF_KNACKEFFECT_HAMMER_A".into(), 0.0, 100.0, false)); g.shake = (0.4, 2.5);
            g.glasses.remove(k); t.skip = true;
            let n = [0, chance(0.5) as i32, 1, 2][lv]; for _ in 0..n { t.queued.push((1, 0)) }
        }
        7 => t.queued.push((101 + lv as i32, 107)),
        8 => { let front = coin(g, lv).await; let d = if front { 30 } else { 40 }; /* the multiplying rules only apply to glasses put on the table */ let v = g.drink_alcohol(d).clamp(-99, 99); let x = &mut g.glasses[k]; x.drink = d; x.alcohol = Some(v); x.open = true; g.screen_flip = Some(("PF_KNACKEFFECT_SMOKE_A".into(), 0.0, 60.0, false)); }
        9 => { t.kiss = true; t.empty_next = Some(lv as i32) }
        10 => { let n = g.s.hand.len(); for j in 0..n { if g.s.hand[j].0 < 100 { let c = draw_any(g); g.s.hand[j] = (c, 0) } } if chance([0.0, 0.25, 0.5, 1.0][lv]) { g.s.hand.push((1, 0)) } g.se("KnackCardServe"); }
        _ => {}
    }
    if let Some(r) = a["ReactionScript"].as_str() { g.run_with(r, &args).await; }
    matches!(id, 2 | 5 | 6 | 9)
}
/// The coin toss: true = heads.
pub async fn coin(g: &mut G, lv: usize) -> bool {
    let f = format!("PF_COINFLIP_A_1212_{}", lv.min(3));
    let id = g.se_as("Cointoss", "coin", true);
    let mut s = 0.0f32;
    let mut face = true;
    let mut stop = 0.0f32;
    loop {
        let fr = g.room.frame_of(&f, s, true);
        let (n, fps) = g.room.flip_len(&f);
        g.paint(&mut |g, d| {
            draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, 0.5));
            let c = vec2(d.w / 2.0, d.h / 2.0 - 50.0);
            if stop == 0.0 { g.flip2d(&f, fr, c, 512.0, 1.0) } else if let Some(t) = gfx::tex(if face { "T_COINFLIP_I_TYPEA" } else { "T_COINFLIP_I_TYPEB" }) { let k = 512.0 * (1.0 + 0.12 * (1.0 - stop * 5.0).max(0.0)); gfx::img(&t, Rect::new(c.x - k / 2.0, c.y - k / 2.0, k, k), WHITE) }
        }).await;
        if over(g) { return true }
        if stop > 0.0 { stop += g.dt; if stop > 1.1 { return face } continue }
        s += g.dt;
        if s > 0.4 && (g.input.tap || s > 12.0) {
            let k = ((s * fps) as usize % n.max(1)) as f32 / n.max(1) as f32;
            face = (k * 2.0).fract() < 0.5;
            stop = 0.001; audio::stop(id, 0.05); g.se("Cointoss_Decided");
        }
    }
}

// ---- glasses and toast ----
async fn glasses_phase(g: &mut G, t: &mut Turn) {
    let live = |g: &G, t: &Turn| -> Vec<usize> { (0..g.glasses.len()).filter(|i| g.glasses[*i].gone == 0.0 && !t.mine.contains(i) && !t.hers.contains(i)).collect() };
    // after a broken glass only the hostess drinks
    if t.skip { g.wait(0.5).await } else {
        g.event_flags.remove("glass");
        g.run("CS_Battle_Glass_Wait_Select").await; if over(g) { return }
        let k = g.picked.min(g.glasses.len() - 1);
        t.mine.push(k);
        take(g, k, 1);
        let two = t.twice && live(g, t).len() > 0;
        g.hands = Hands { anim: "T2DArray_Player_WaitCheer".into(), from: 0.0, max: 1, stay: true, on: true, sides: if two { 1 } else { 0 } };
        g.run("CS_Battle_Glass_Selected").await; if over(g) { return }
        if two {
            // the left hand holds the first glass; move the camera close again for the second one
            g.wait(0.35).await;
            loop { g.run("CS_Battle_Glass_Wait_Select").await; if over(g) { return } let k = g.picked.min(g.glasses.len() - 1); if !t.mine.contains(&k) { t.mine.push(k); take(g, k, 1); break } g.se("KnackCardError"); }
            g.hands = Hands { anim: "T2DArray_Player_WaitCheer".into(), from: 0.0, max: 1, stay: true, on: true, sides: 2 };
            g.run("CS_Battle_Glass_Selected").await;
        }
    }
    if over(g) { return }
    g.wait(0.5).await;
    if !t.mine.is_empty() && !g.hands.on { g.hands = Hands { anim: "T2DArray_Player_WaitCheer".into(), from: 0.0, max: 1, stay: true, on: true, sides: 0 } }
    for _ in 0..if t.bell { 2 } else { 1 } {
        let v = live(g, t);
        if v.is_empty() { break }
        let k = v[rand::gen_range(0, v.len())];
        t.hers.push(k); take(g, k, 2); g.se("SelectGlass");
        g.wait(0.5).await;
    }
}
fn soak(g: &G) -> i32 { g.s.hand.iter().map(|c| match c.0 { 101..=104 => -(c.0 - 100), 201..=204 => c.0 - 200, _ => 0 }).sum() }
/// Both drink. Returns true when the round ends.
async fn cheers(g: &mut G, t: &mut Turn) -> bool {
    let val = |g: &G, v: &[usize]| -> Vec<i32> { v.iter().map(|i| g.glasses[*i].alcohol.unwrap_or(0)).collect() };
    let (mv, hv) = (val(g, &t.mine), val(g, &t.hers));
    let kind = |g: &G, v: &[usize]| -> Vec<usize> { v.iter().map(|i| g.glasses[*i].drink).collect() };
    let kinds = (kind(g, &t.mine), kind(g, &t.hers));
    let extra = soak(g);
    let mut mine: i32 = mv.iter().map(|v| if *v > 0 { (*v + extra).max(0) } else { *v }).sum();
    if t.twice && chance(t.half) { mine /= 2 }
    let mut hers: i32 = hv.iter().sum();
    if rule(g, 13) { hers = -hers }
    let will = g.s.fam_alcohol + hers + if t.kiss { mine } else { 0 };
    let busts = |g: &G, a: i32| if rule(g, 14) { a >= g.s.fam_max + 10 } else { a >= g.s.fam_max };
    if busts(g, will) && advances(g) && (t.kiss || g.s.alcohol + mine < my_max(g)) { g.event_flags.insert("final".into()); }
    let fin = sealed(g);
    // remove the two glasses from the table
    for i in t.mine.iter().chain(&t.hers) { if g.glasses[*i].gone == 0.0 { g.glasses[*i].gone = 0.001 } }
    g.run("CS_Battle_Judge_Start").await;
    g.hud = false; g.coin_ui = false;
    let sides = if t.mine.len() > 1 { 2 } else { 0 };
    // the hands start with the film, not while it is still being opened
    let l = g.play_fam(&format!("{ANIM}{}", if fin { "FinalCheers" } else { "Cheers" }), None);
    g.fam_on().await;
    g.hands = Hands { anim: "T2DArray_Player_Cheer".into(), from: 0.0, max: 24, stay: true, on: !t.mine.is_empty(), sides };
    g.side("CS_Battle_Cheers");
    let hot = hv.iter().any(|v| *v >= 4);
    let drink = g.open_fam(&format!("{ANIM}{}", if fin { "FinalDrink" } else if hot { "Drink.Strong" } else { "Drink.Weak" }));
    g.wait(0.22).await; g.se("CheersReaction");
    // both animations end, then a pause of half a second and ten frames
    g.wait(l.max(1.0) - 0.22 + 0.5 + 10.0 / 24.0).await;
    if over(g) { return true }
    let l = g.play_fam(&drink, None);
    g.fam_on().await;
    g.hands = Hands { anim: "T2DArray_Player_Drink".into(), from: 0.0, max: 35, stay: false, on: !t.mine.is_empty(), sides };
    g.nega = (0.0, if mine < 5 || !g.m.effects { 0.0 } else if !t.kiss && g.s.alcohol + mine >= my_max(g).min(99) { 1.0 } else { 0.3 });
    let result = g.open_fam(&format!("{ANIM}{}", if fin { "FinalResult" } else if hot { "Result.Strong" } else { "Result.Weak" }));
    g.wait(0.22).await; g.se("Drinking");
    let mut spent = 0.22;
    if t.mine.len() > 1 { g.wait(0.3).await; g.se("Drinking"); spent += 0.3 }
    g.wait((l - spent).clamp(1.0, 5.0)).await;
    if over(g) { return true }
    // score count
    g.coin_ui = true;
    let l = g.play_fam(&result, None);
    g.sit(Seat::Board, 0.5); g.board_turn.go(1.0, 0.5);
    let mut w = Tree::new("WB_MainGame_DrinkResult");
    let set = |g: &G, w: &mut Tree, who: &str, v: &[i32], d: &[usize], n: &[&str]| { for (k, x) in v.iter().enumerate().take(2) { let im = w.n(&format!("Image_Drink_{who}_{}", n[k])); im.image(g.drink(*d.get(k).unwrap_or(&10))["Icon"].as_str().unwrap_or("")); im.s.va = 'F'; im.show(true); let q = format!("Number{who}{}", n[k]); w.n(&q).show(true); digits(w, &q, *x); } };
    set(g, &mut w, "Fam", &hv, &kinds.1, &["00", "01"]);
    let dur = |n: i32| 0.5 + 0.125 * (n.abs().clamp(1, 5) - 1) as f32;
    let was = g.s.fam_alcohol;
    g.s.fam_alcohol = (was + hers).clamp(0, 999);
    show_scores(g, dur(hers)); g.count_notes(hers, dur(hers));
    hold(g, &mut w, dur(hers) + 0.2).await; if over(g) { return true }
    set(g, &mut w, "Player", &mv.iter().map(|v| if *v > 0 { (*v + extra).max(0) } else { *v }).collect::<Vec<_>>(), &kinds.0, &["00", "01"]);
    if t.kiss { g.event_flags.insert("kiss".into()); } else {
        g.s.alcohol = (g.s.alcohol + mine).max(0);
        g.s.xp += mine.max(0); g.s.drunk_total += mine.max(0);
        // without a glass there is nothing to compare: the limit stays
        if rule(g, 17) && !mv.is_empty() && mv.iter().max().unwrap_or(&0) <= hv.iter().max().unwrap_or(&0) { g.s.drop += 10 }
        show_scores(g, dur(mine)); g.count_notes(mine, dur(mine));
    }
    drunk(g);
    let hi = mv.iter().any(|v| *v >= 4);
    g.side(if hi { "CS_Battle_Drink_High" } else { "CS_Battle_Drink_Low" });
    if mine >= 8 { g.shake = (0.4, 1.8) }
    hold(g, &mut w, dur(mine) + 0.5).await; if over(g) { return true }
    // show the glass nobody took
    for x in &mut g.glasses { if x.gone == 0.0 { x.open = true } }
    hold(g, &mut w, (l - 1.6).clamp(0.5, 1.8)).await; if over(g) { return true }
    if t.kiss {
        g.run("CS_Battle_Knack_SottoKiss_AfterCheer").await; if over(g) { return true }
        g.s.fam_alcohol = (g.s.fam_alcohol + mine).clamp(0, 999); show_scores(g, 0.8); g.count_notes(mine, 0.8); g.wait(1.0).await;
    }
    g.sit(Seat::Bottles, 0.5); g.board_turn.go(0.0, 0.5);
    let she = busts(g, g.s.fam_alcohol);
    if !she && rule(g, 14) && g.s.fam_alcohol >= g.s.fam_max { g.s.fam_alcohol = (g.s.fam_max - 6).max(0); show_scores(g, 0.6); }
    let me = g.s.alcohol >= my_max(g);
    let up = t.hers.len() as i32 * factor(g);
    if up > 0 { g.se("GainTP"); }
    g.s.gauge += up;
    for d in kinds.0.iter() { if let Some(c) = (match d { 50 => Some(8), 60 => Some(5), 70 => Some(9), 80 => Some(6), 90 => Some(4), 100 => Some(10), 110 => Some(7), _ => None }) { t.queued.push((c, 0)) } }
    if !(she || me) { return false }
    g.hud = false; g.fam_side = None;
    g.s.rules.clear();
    if she && me {
        g.run("CS_Battle_Draw").await; if over(g) { return true }
        g.s.mid = false; g.s.retry = false; g.board.go(1.0, 0.0); g.changed = true; g.mode = Mode::Duel;
    } else if she {
        g.run("CS_Battle_Win").await;
    } else if g.s.lp <= 0 {
        g.run("CS_EVENT_020_00").await; if over(g) { return true }
        g.run("CS_Battle_GameOver").await;
        menus::growth(g, "#SYS_05BTN_END_010", g.s.level == 5).await;
    } else {
        let a = [("RemainLife", g.s.lp as i64)];
        g.run_with("CS_Battle_Lose", &a).await;
    }
    if !over(g) { g.changed = true }
    true
}
async fn hold(g: &mut G, w: &mut Tree, sec: f32) { let mut s = 0.0; while s < sec && !over(g) { let m = &mut *w; g.paint(&mut |_, d| m.draw(d, Pointer::default())).await; s += g.dt } }
fn digits(w: &mut Tree, at: &str, n: i32) {
    let a = n.abs().min(99);
    let f = |d: i32| format!("N2_{d}_Number_blackborder");
    let two = a > 9 || n < 0;
    w.n(&format!("{at}/WidgetSwitcher_0")).idx = two as usize;
    if !two { w.n(&format!("{at}/Image00")).image(&f(a)); return }
    w.n(&format!("{at}/ImageLead")).show(n < 0);
    w.n(&format!("{at}/Image10")).show(a > 9); w.n(&format!("{at}/Image10")).image(&f(a / 10)); w.n(&format!("{at}/Image11")).image(&f(a % 10));
}

// ---- new cards ----
async fn draw_phase(g: &mut G, t: &mut Turn) {
    g.s.rules.clear();
    g.glasses.clear();
    g.hud = true;
    idle(g);
    for c in &mut g.s.hand { if c.1 < 0 { c.1 = 0 } if c.0 > 100 { c.1 -= 1 } }
    let gone = g.s.hand.iter().filter(|c| c.0 > 100 && c.1 <= 0).count();
    if gone > 0 { g.se("KnackCardVanish"); }
    g.s.hand.retain(|c| c.0 < 100 || c.1 > 0);
    let mut new: Vec<(i32, i32)> = vec![];
    for _ in &t.mine { new.push((draw_base(g), 0)) }
    for (c, st) in t.queued.drain(..) { if st == 107 { for _ in &t.mine { new.push((c, 2)) } } else { new.push((c, 0)) } }
    if let Some(n) = t.empty_next { g.s.hand.clear(); new = (0..n).map(|_| (1, 0)).collect(); g.se("KnackCard_Lost"); }
    if new.is_empty() { return }
    menus::help_once(g, "HELP_030").await;
    let mut w = Tree::new("WB_MainGame_DrawCard");
    w.n("DiscardCoin").show(false);
    let mut s = 0.0f32;
    let end = 0.5 + 0.5 + 0.8 + 0.12 * new.len() as f32;
    let mut said = 0;
    while s < end && !over(g) {
        let (m, nw) = (&mut w, &new);
        m.alpha = (s * 5.0).min(1.0) * ((end - s) * 5.0).clamp(0.0, 1.0);
        g.paint(&mut |g, d| {
            m.draw(d, Pointer::default());
            for (i, c) in nw.iter().enumerate() {
                let q = ((s - 0.12 * i as f32) * 3.4).clamp(0.0, 1.0);
                let e = 1.0 - (1.0 - q).powi(3);
                let gap = (260.0f32).min(1400.0 / nw.len() as f32);
                let lv = if c.0 > 100 { 0 } else { level_of(g, c.0).unwrap_or(g.s.rank(c.0) as usize) };
                put_card(&if e < 0.5 { "T_CARD_I_99_Background".to_string() } else { face_of(g, c.0, lv) }, vec2(d.w / 2.0 + (i as f32 - (nw.len() as f32 - 1.0) / 2.0) * gap, d.h / 2.0 - 50.0 + (1.0 - e) * 700.0), 0.0, 0.95, Color::new(1.0, 1.0, 1.0, m.alpha));
            }
        }).await;
        s += g.dt;
        if s > 0.12 * said as f32 && said < new.len() { said += 1; g.se("KnackCardServe"); }
        if g.input.tap && s > 0.5 && s < end - 0.25 { s = end - 0.25 }
    }
    g.s.hand.extend(new);
    if over(g) { return }
    discard(g).await;
}
async fn discard(g: &mut G) {
    let count = |g: &G| g.s.hand.iter().filter(|c| c.0 < 100).count() as i32;
    let lim = hand_limit(g).max(1);
    if count(g) <= lim { return }
    let mut w = Tree::new("WB_MainGame_BeforeStart_V2");
    for n in ["WidgetSwitcher", "WB_MainGame_DialogueText", "StatusCheckButton", "KnackTaxCoin", "WB_ChoiseHandItem_Right", "WB_CommonDialogue"] { w.n(n).show(false) }
    w.n("DiscardMessageBox").show(true); w.text("DiscardMessageText", &ui::tr("#SYS_05BTN_ING_080"));
    let mut b = Tree::new("WB_TutorialDialogButton");
    b.text("NavText", &ui::tr("#SYS_05BTN_ING_081"));
    let mut sel: Option<usize> = None;
    while count(g) > lim && !over(g) {
        let (m, bt) = (&mut w, &mut b);
        let mut hit = None;
        g.framed = true;
        g.paint(&mut |g, d| { let p = g.input.p; draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, 0.45)); m.draw(d, p); hit = draw_hand(g, None, d, sel, p.pos, 0.0); if sel.is_some() { bt.draw(Rect::new(d.w / 2.0 - 235.0, d.h / 2.0 - 160.0, 470.0, 82.0), p) } }).await;
        if menus::poll(g).await { continue }
        if b.clicked("NavButton") && sel.is_some() || is_key_pressed(KeyCode::Enter) && sel.is_some() {
            let i = sel.take().unwrap();
            g.se("KnackCard_Lost");
            // the card burns in its place, then the others close the gap
            let mut s = 0.0;
            while s < BURN + BURN_REST && !over(g) {
                let m = &mut w;
                g.framed = true;
                g.paint(&mut |g, d| { draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, 0.45)); m.draw(d, Pointer::default()); draw_hand_burning(g, d, i, s) }).await;
                s += g.dt;
            }
            g.s.hand.remove(i); g.coins(20); g.se("GainCoins");
        } else if g.input.p.released { if let Some(h) = hit { if g.s.hand[h].0 < 100 { sel = Some(h); g.se("FocusButton"); } else { g.se("KnackCardError"); } } }
        else if is_key_pressed(KeyCode::Right) { sel = Some(sel.map(|x| (x + 1) % g.s.hand.len()).unwrap_or(0)) }
    }
}

// ---- the hostess's rules ----
fn allowed(g: &G, id: i32) -> bool {
    if g.asset(&format!("DA_FamSkillItem_{id:04}"))["bIsEnabled"] == false { return false }
    let sp = unlocked(g).len();
    match id { 5 => sp >= 1, 7 => sp >= 2, 6 => g.s.ever_keys.iter().any(|k| k == "KEY_AUREA_FRAGMENT") && (g.s.hard || g.s.fam_alcohol * 2 >= g.s.fam_max), _ => true }
}
/// How much likelier a pair with this rule is in Hard mode.
fn hard_weight(g: &G, id: i32) -> f32 {
    if !g.s.hard { return 1.0 }
    let name = format!("DA_FamSkillItem_{id:04}");
    g.asset("DA_MainGameRule")["HardModifiers"]["FamSkillComboWeightMultipliers"].as_array().into_iter().flatten().find(|m| m["SkillItem"] == *name).and_then(|m| m["Multiplier"].as_f64()).unwrap_or(1.0) as f32
}
fn offer(g: &G, not: &[i32]) -> Option<(Vec<i32>, i32)> {
    let l = g.asset(&format!("DA_GameLevel_0{}", g.s.level));
    let id = |v: &Value| v.as_str().and_then(|x| x.rsplit('_').next()).and_then(|x| x.parse::<i32>().ok()).unwrap_or(0);
    let w = |x: &Value| x["Weight"].as_f64().unwrap_or(1.0) as f32 * if x["WeightScaling"] == "FamAlcoholHalfDouble" && g.s.fam_alcohol * 2 >= g.s.fam_max { 2.0 } else { 1.0 };
    let one = |g: &G, not: &[i32]| -> Option<(i32, i32)> { let a = l["FamSkillItems"].as_array()?; let q: Vec<f32> = a.iter().map(|x| { let i = id(&x["SkillItem"]); if allowed(g, i) && !not.contains(&i) { w(x) } else { 0.0 } }).collect(); let k = pick(&q)?; Some((id(&a[k]["SkillItem"]), num(&a[k]["ChangeCost"]))) };
    let combo = if g.s.level == 5 { match g.table_level() { 1 => 0.0, 2 => 0.4, 3 => 0.7, _ => 1.0 } } else { l["FamSkillComboBaseChance"].as_f64().unwrap_or(0.0) as f32 };
    if chance(combo) {
        if let Some(a) = l["FamSkillCombos"].as_array().filter(|a| !a.is_empty()) {
            let q: Vec<f32> = a.iter().map(|x| { let (p, r) = (id(&x["SkillItem"]), id(&x["PartnerSkillItem"])); if x["bRandomPair"] == true { w(x) } else if allowed(g, p) && allowed(g, r) && !(not.contains(&p) && not.contains(&r)) { w(x) * hard_weight(g, p) * hard_weight(g, r) } else { 0.0 } }).collect();
            if let Some(k) = pick(&q) { if a[k]["bRandomPair"] != true { return Some((vec![id(&a[k]["SkillItem"]), id(&a[k]["PartnerSkillItem"])], num(&a[k]["ChangeCost"]))) } }
        }
        if let (Some(x), Some(y)) = (one(g, not), None::<(i32, i32)>.or_else(|| { let x = one(g, not)?; Some(x) })) { let mut y = y; for _ in 0..12 { if y.0 != x.0 { break } y = one(g, not)? } if x.0 != y.0 { return Some((vec![x.0, y.0], (x.1 + y.1) * 7 / 10)) } }
    }
    one(g, not).map(|x| (vec![x.0], x.1))
}
pub fn rule_text(g: &G, id: i32) -> (String, String) { let a = g.asset(&format!("DA_FamSkillItem_{id:04}")); (ui::tr(a["ItemName"].as_str().unwrap_or("")), ui::tr(a["SkillDataMap"][0][1]["RankDataMap"][0][1]["SkillDescriptionMain"].as_str().unwrap_or(""))) }
/// Fills the rule window of `w`.
pub fn rule_text_in(g: &G, w: &mut Tree, id: i32) {
    let (name, what) = rule_text(g, id);
    w.text("Dialogue/Text_Type", &ui::tr("#SYS_05BTN_ING_060")); w.text("Dialogue/Text_Heading", &name); w.text("Dialogue/00_Text_Main", &what);
    for n in ["Image_Line", "WidgetSwitcher_Bottom", "HelpButton_FamKnack", "HelpButton_DrunkKnack"] { w.n(&format!("Dialogue/{n}")).show(false) }
}
/// One window per rule; with two rules, the first one stands above the other.
fn rule_windows(g: &G, ids: &[i32]) -> Vec<Tree> {
    ids.iter().take(2).enumerate().map(|(k, id)| {
        let mut w = Tree::new("WB_MainGame_SuggestFamRule");
        rule_text_in(g, &mut w, *id);
        if k == 0 && ids.len() > 1 { w.n("Dialogue").rt[1] = -244.0 }
        w
    }).collect()
}
async fn rule_phase(g: &mut G) {
    if g.s.gauge < 3 { return }
    g.s.gauge -= 3;
    let Some((mut ids, mut cost)) = offer(g, &[]) else { return };
    let first = g.m.see("rule_first");
    let mut round = 0;
    let mut hands: Option<Choice> = None;
    loop {
        g.play_fam(&format!("{ANIM}Suggest"), None);
        if round == 0 { menus::help_once(g, "HELP_040").await }
        if let Value::Array(_) = g.script("CS_Battle_FamRule_Suggest") {
            let mut v = crate::vm::Vm::new(&g.script("CS_Battle_FamRule_Suggest"));
            v.args.insert("IsFirst".into(), (first && round == 0) as i64); v.args.insert("FamSkillID".into(), ids[0] as i64); v.args.insert("PartnerFamSkillID".into(), *ids.get(1).unwrap_or(&0) as i64);
            g.fam_side = Some(v);
        }
        stay(g, &mut hands, 0.2).await; if over(g) { return }
        let mut w = rule_windows(g, &ids);
        let ok = g.s.coins >= cost;
        if hands.is_none() {
            let mut t = 0.0;
            while t < 0.2 { g.paint(&mut |_, d| for w in &mut w { w.draw(d, Pointer::default()) }).await; t += g.dt; if over(g) { return } }
        }
        let c = hands.get_or_insert_with(|| Choice { quick: true, mute: true, ..Choice::new(&ui::tr("#SYS_05BTN_ING_050"), Some(cost), &ui::tr("#SYS_05BTN_ING_051"), None, ok, true) });
        c.price(cost, ok);
        let yes = c.pick(g, &mut |_, d| for w in &mut w { w.draw(d, Pointer::default()) }).await;
        if over(g) { return }
        if yes { break }
        g.coins(-cost); g.se("LoseCoins");
        if let Some(n) = offer(g, &ids) { ids = n.0; cost = n.1 }
        round += 1;
    }
    // a rule without category has the film as picture, the others have their own
    let cat = |g: &G, i: i32| g.asset(&format!("DA_FamSkillItem_{i:04}"))["CutInCategory"].as_str().unwrap_or("").to_string();
    let mut c: Vec<String> = ids.iter().map(|i| cat(g, *i)).collect();
    c.sort_by_key(|x| match x.as_str() { "Bottle" => 0, "Rule" => 1, _ => 2 });
    let c = c.concat();
    g.event_flags.retain(|f| !f.starts_with("cut")); g.event_flags.insert(format!("cut{c}"));
    g.play_fam(&format!("{ANIM}Suggest.Yes"), None);
    g.run("CS_Battle_FamRule_CutIn").await;
    if over(g) { return }
    g.se("SealHostess");
    g.s.rules = ids.clone();
    if rule(g, 6) { g.s.fam_alcohol /= 2; show_scores(g, 0.6) }
    if rule(g, 2) { g.s.gauge = 3 }
    if rule(g, 7) { for i in 0..g.s.hand.len() { if g.s.hand[i].0 < 100 { let c = draw_any(g); g.s.hand[i].0 = c } } g.se("KnackCardServe"); }
    if rule(g, 15) { let v: Vec<usize> = (0..g.s.hand.len()).filter(|i| g.s.hand[*i].0 < 100).collect(); if !v.is_empty() { let k = v[rand::gen_range(0, v.len())]; g.s.hand[k] = (201, 2); g.se("KnackCard_Lost"); } }
    g.wait(0.5).await;
}
