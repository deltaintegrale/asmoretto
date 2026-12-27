// SPDX-License-Identifier: GPL-3.0-only
//! Windows: title, settings, game menu, level-up, notes, choices, and the script commands that wait for the player.
use crate::audio::{self, Kind};
use crate::duel;
use crate::game::{Mode, Tw, G};
use crate::gfx::{self, Face};
use crate::save::{Meta, Save};
use crate::search;
use crate::ui::{self, Node, Pointer, Tree};
use crate::video::Video;
use crate::vm::Vm;
use macroquad::prelude::*;
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;

fn part(name: &str, id: &str) -> Node { let mut n = Tree::new(name).root; n.n = id.into(); n }
fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn off() -> Pointer { Pointer { pos: vec2(-9e3, -9e3), ..Default::default() } }

// ---- small helpers ----
pub fn skip_hit(g: &mut G) -> bool { g.skip || g.skip_tree.clicked("SkipButton") || g.hud_tree.clicked("GameMenuOpenButton") }
/// Opens the menu when its button or the back key was pressed.
pub async fn poll(g: &mut G) -> bool {
    if (g.hud || g.coin_ui) && g.hud_tree.clicked("HelpButton") { g.ask = Some(if g.hud_tree.clicked("WB_Coin") { "HELP_030" } else { "HELP_000" }.into()) }
    // each active rule has its own help button
    if g.hud { for (k, n) in ["WB_Guide_Button", "HelpButton_ActiveFamKnack2"].iter().enumerate() { if g.hud_tree.clicked(n) { g.ask = g.s.rules.get(k).map(|r| format!("rule{r}")) } } }
    if let Some(k) = g.ask.take() { g.hud_tree.click.clear(); help(g, &k).await; return true }
    if !(g.hud || g.control) || !(g.hud_tree.clicked("GameMenuOpenButton") || g.input.back) { return false }
    g.input.back = false;
    game_menu(g).await;
    true
}
/// Shows a window until one of its buttons is pressed; returns the button's name ("" = back).
async fn until(g: &mut G, w: &mut Tree, keys: &[&str], back: bool) -> String {
    let (mut hot, mut s) = (String::new(), 0.0f32);
    loop {
        w.alpha = (s * 6.0).min(1.0);
        g.show(&mut [w]).await;
        s += g.real;
        if g.quit { return String::new() }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if s < 0.2 { continue }
        for k in keys { if w.clicked(k) { g.se("ClickButton"); g.input.tap = false; return k.to_string() } }
        if g.input.back && back { g.input.back = false; g.se("CancelSelected"); return String::new() }
        if (is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space)) && keys.len() == 1 { g.se("ClickButton"); return keys[0].to_string() }
    }
}
pub async fn confirm(g: &mut G, text: &str) -> bool {
    let mut w = Tree::new("WB_Setting_Confirm");
    w.text("MessageText", text);
    g.se("Opendialog");
    until(g, &mut w, &["YesButton", "NoButton"], true).await == "YesButton"
}
/// Shows a note or a help text.
pub async fn note(g: &mut G, title: &str, text: &str, sub: &str) {
    let mut w = Tree::new("WB_TutorialDialog");
    w.text("Text_Title", title); w.text("Text_Body", text);
    if !sub.is_empty() { w.n("Text_SubTitle").show(true); w.text("Text_SubTitle", sub) }
    until(g, &mut w, &["OkButton"], true).await;
}
pub async fn help_once(g: &mut G, k: &str) {
    if g.m.seen.iter().any(|x| x == k) || !ui::has_text(&format!("{k}_TEXT")) { return }
    g.m.see(k);
    if k == "HELP_000" { g.m.see("first"); }
    let f = std::mem::replace(&mut g.frozen, true);
    g.se("OpenInfoPanel");
    note(g, &format!("#{k}_TITLE"), &format!("#{k}_TEXT"), "").await;
    g.frozen = f;
}
async fn help(g: &mut G, k: &str) {
    if let Some(id) = k.strip_prefix("card").and_then(|s| s.parse::<i32>().ok()) {
        let mut w = Tree::new("WB_SoulKnackHelpDialog");
        w.n("RankPanelBox").ch = ranks(g, id);
        g.se("OpenInfoPanel");
        until(g, &mut w, &["OkButton"], true).await;
        return
    }
    if let Some(id) = k.strip_prefix("rule").and_then(|s| s.parse::<i32>().ok()) {
        let mut w = Tree::new("WB_MainGame_FamKnackHelpDialog");
        duel::rule_text_in(g, &mut w, id);
        g.se("OpenInfoPanel");
        until(g, &mut w, &["OkButton"], true).await;
        return
    }
    g.se("OpenInfoPanel"); note(g, &format!("#{k}_TITLE"), &format!("#{k}_TEXT"), "").await }
fn need(g: &G, lv: i32) -> i32 { g.db["tables"]["DT_PlayerLevelStatus"][lv.to_string()][if g.s.hard { "XPToThisLevelHard" } else { "XPToThisLevel" }].as_i64().unwrap_or(0) as i32 }
fn table(g: &G, lv: i32, k: &str) -> i32 { g.db["tables"]["DT_PlayerLevelStatus"][lv.to_string()][k].as_i64().unwrap_or(0) as i32 }

// ---- card list, opened from the bottle choice ----
pub async fn hand_check(g: &mut G) {
    let mut w = Tree::new("WB_MainGame_HandCheck");
    let mut info = Tree::new("WB_CommonDialogue");
    info.n("HelpButton_FamKnack").show(false); info.n("HelpButton_DrunkKnack").show(false);
    let mut sel: Option<usize> = None;
    loop {
        let (a, b) = (&mut w, &mut info);
        let mut hit = None;
        if let Some((id, st)) = sel.and_then(|i| g.s.hand.get(i)).copied() {
            let lv = duel::level_of(g, id).unwrap_or(0);
            let (n, d) = if st == -2 { ("?".into(), String::new()) } else { duel::about(g, id, lv) };
            b.text("Text_Type", "#SYS_05BTN_ING_020"); b.text("Text_Heading", &n); b.text("00_Text_Main", &d);
            b.text("00_Text_NeedValue_01", &if id < 100 && st != -2 { format!("  {}", duel::need(g, id, lv)) } else { "  -".into() });
        }
        g.paint(&mut |g, d| {
            draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, 0.6));
            let p = g.input.p;
            hit = duel::draw_hand(g, None, d, sel, p.pos, 0.0);
            if sel.is_some() { b.draw(Rect::new(d.w / 2.0 - 492.0, 190.0, 984.0, 234.0), off()) }
            a.draw(d, p);
        }).await;
        if g.quit { return }
        if hit.is_some() && hit != sel && (g.input.p.hover || g.input.p.released) { sel = hit; g.se("FocusButton"); }
        if w.clicked("BackButton") || g.input.back { g.input.back = false; g.se("CancelSelected"); return }
    }
}

// ---- videos of the player's hands ----
pub async fn skill_movie(g: &mut G, movie: &str, script: &str, args: &[(&str, i64)]) {
    let mut vm = Vm::new(&g.script(script));
    for (k, v) in args { vm.args.insert(k.to_string(), *v); }
    let v = Rc::new(RefCell::new(Video::open(movie, false, true)));
    g.screen = Some(v.clone()); g.screen_key = true; g.screen_keep = false;
    let (mut done, mut t) = (script.is_empty(), 0.0f32);
    // full-screen scene; it can be skipped with its button, a tap or the back key
    let was = (g.hud, g.coin_ui);
    let from = audio::mark();
    g.hud = false; g.coin_ui = false; g.can_skip = true;
    while !(v.borrow().ended && done) && t < 14.0 && !g.skip && !g.quit {
        if !done { done = vm.side(g) }
        g.frame().await;
        t += g.dt;
        if g.input.back { g.input.back = false; g.skip = true }
    }
    if g.skip { audio::stop_since(from, 0.12); if !done { g.talk.on = false } }
    // skip only this scene, not the following ones
    g.skip = false; g.can_skip = false; g.input.tap = false;
    (g.hud, g.coin_ui) = was;
    g.screen = None;
}

// ---- level-up ----
fn status(g: &G, lv: i32) -> [(&'static str, i32); 4] { [("#SYS_05BTN_MNU_020", table(g, lv, "AlcoholMax")), ("#SYS_05BTN_MNU_021", table(g, lv, "LP")), ("#SYS_05BTN_MNU_022", 3 + table(g, lv, "KnackCount")), ("#SYS_05BTN_MNU_023", table(g, lv, "HandLimit"))] }
/// The level-up glass. With `ends`, the choice between title and retry follows.
async fn levels(g: &mut G, ends: Option<(&str, bool)>) -> bool {
    let mut w = Tree::new("WB_GameOver");
    w.text("SkipButton/LabelText", "#SYS_05BTN_EVT_000");
    w.text("Text_MaxLevel", "20");
    // smoke texture in the background
    let mut sheet = Node::clone(w.n("Frame")); sheet.n = "Smoke".into(); sheet.image("DialogueBox_sub"); sheet.s.an = [0.0, 0.5, 1.0, 0.5]; sheet.s.c = Some([75.0, -285.0, 75.0, 640.0]); w.root.ch[0].ch.insert(1, sheet);
    let old = g.s.plevel;
    let (mut lv, mut from, mut to) = (old, g.s.xp_was as f32, g.s.xp);
    let (mut s, mut n) = (0.0f32, 0u32);
    let mut ok = part("WB_TutorialDialogButton", "OkButton");
    ok.s.ha = 'C'; ok.s.pad = [0.0, 60.0, 0.0, 0.0];
    let (mut up, mut done) = (0.0f32, false);
    let mut count = 0u32;
    if g.s.xp != g.s.xp_was { count = g.se_as("LevelCountUp", "count", true); }
    let show = |g: &mut G, w: &mut Tree, lv: i32, x: f32, a: f32| {
        let nx = need(g, lv + 1).max(1);
        w.text("Text_CurrentLevel", &lv.to_string());
        w.text("Text_CurrentXP", &(x as i32).to_string()); w.text("Text_NextXP", &if lv >= 20 { "MAX".into() } else { nx.to_string() });
        w.alpha = a;
        if let Some(b) = w.n("WB_GameOver_Gauge").find_mut("ProgressBar") { b.k_fill = if lv >= 20 { 1.0 } else { x / nx as f32 } }
        let _ = g;
    };
    let mut gained: Vec<(i32, i32)> = vec![];
    loop {
        // count the points up
        if !done {
            if s > 0.5 {
                let nx = need(g, lv + 1).max(1) as f32;
                from += (nx * 0.9).max(12.0) * g.dt;
                if lv < 20 && from >= nx && to as f32 >= nx {
                    to -= nx as i32; from = 0.0; lv += 1; gained.push((lv - 1, lv)); up = 1.0;
                    g.se("LevelUp");
                } else if from >= to as f32 || lv >= 20 { from = to as f32; done = true; audio::stop(count, 0.05); if lv > old { g.se("StatUp"); } }
            }
        } else if n == 0 {
            n = 1;
            let mut rows = vec![];
            // always show the four lines; stats that increased show the old value, an arrow and the new value
            let (a, b) = (status(g, old), status(g, lv));
            for i in 0..4 {
                let mut r = part("WB_GameOver_StatusUp", &format!("row{i}"));
                let grew = a[i].1 != b[i].1;
                if let Some(t) = r.find_mut("Text_Category") { t.x = a[i].0.into() }
                if let Some(t) = r.find_mut("Text_Old") { t.x = a[i].1.to_string(); if !grew { t.v = ui::Vis::Hidden } }
                if let Some(t) = r.find_mut("Image_Arrow") { if !grew { t.v = ui::Vis::Hidden } }
                if let Some(t) = r.find_mut("Text_New") { t.x = b[i].1.to_string(); if !grew { t.col = Some([1.0; 4]); t.s.ha = 'C' } }
                rows.push(r);
            }
            if ends.is_none() { rows.push(ok.clone()) }
            w.n("VerticalBox_StatusUpRoot").ch = rows;
            w.n("SkipButton").show(false);
            s = 0.0;
        }
        up = (up - g.dt * 2.0).max(0.0);
        show(g, &mut w, lv, from, 1.0);
        w.n("Text_CurrentLevel").rt = [0.0, 0.0, 1.0 + up * 0.5, 1.0 + up * 0.5, 0.0, 0.0, 0.0];
        for i in 0..4 { let k = if n == 1 { ((s - i as f32 * 0.06) * 5.0).clamp(0.0, 1.0) } else { 0.0 }; let r = w.n(&format!("row{i}")); r.op = k; r.rt[1] = 10.0 * (1.0 - k) }
        g.show(&mut [&mut w]).await;
        s += g.dt;
        if g.quit { break }
        if w.clicked("HelpButton") || w.clicked("OpenButton") { help(g, "HELP_060").await; continue }
        if !done && (w.clicked("SkipButton") || g.input.tap && s > 1.0) { while lv < 20 && to >= need(g, lv + 1) { to -= need(g, lv + 1); lv += 1; g.se("LevelUp"); } from = to as f32; }
        if done && n == 1 && s > 0.3 { if ends.is_some() { if s > 0.8 { break } } else if w.clicked("OkButton") || g.input.back || is_key_pressed(KeyCode::Enter) { g.input.back = false; g.se("ClickButton"); break } }
    }
    audio::stop(count, 0.05);
    let plus = table(g, lv, "LP") - table(g, old, "LP");
    g.s.plevel = lv; g.s.xp = to; g.s.xp_was = to; g.s.lp += plus;
    g.s.store();
    let Some((retry, left_only)) = ends else { return false };
    // title or retry
    let mut c = Tree::new("WB_ChoiseSimple");
    let mut v = vec![];
    for (i, t) in [retry, "#SYS_05BTN_END_000"].iter().enumerate() { if i == 0 && left_only { continue } let mut b = part("WB_ChoiseSimpleButton", &format!("pick{i}")); if let Some(x) = b.find_mut("NavText") { x.x = t.to_string() } b.s.pad = [0.0, 0.0, 0.0, 24.0]; v.push(b) }
    c.n("ChoicePanel").ch = v;
    let mut hot = String::new();
    s = 0.0;
    loop {
        c.alpha = (s * 4.0).min(1.0);
        let (a, b) = (&mut w, &mut c);
        g.paint(&mut |g, d| { a.draw(d, off()); let p = g.input.p; b.draw(Rect::new(0.0, d.h * 0.32, d.w, d.h), p) }).await;
        s += g.dt;
        if g.quit { return false }
        if c.hot != hot { hot = c.hot.clone(); g.se("FocusButton"); }
        if s < 0.3 { continue }
        if c.clicked("pick0") { g.se("ClickButton"); return true }
        if c.clicked("pick1") { g.se("ClickButton"); return false }
    }
}
/// After a final defeat or an ending: level up, then retry or return to the title.
pub async fn growth(g: &mut G, retry: &str, left_only: bool) {
    g.control = false; g.hud = false; g.coin_ui = false; g.talk.on = false;
    g.black.go(1.0, 0.0);
    let again = levels(g, Some((retry, left_only))).await;
    audio::stop_kind(Kind::Bgm, 0.8);
    let from = if g.s.retry_from.is_empty() { "duel".to_string() } else { g.s.retry_from.clone() };
    let (lv, xp, hard) = (g.s.plevel, g.s.xp, g.s.hard);
    if let Some(mut k) = Save::recall(&from).or(Save::recall("duel")) {
        k.plevel = lv; k.xp = xp; k.xp_was = xp; k.hard = hard; k.retry = true;
        g.s = k;
        g.s.lp = duel::row(g, "LP");
        g.s.store();
    }
    g.event_flags.retain(|f| !f.starts_with("end"));
    g.comic.on = false; g.ending = None; g.screen = None; g.death = None;
    g.black.go(1.0, 0.0); g.white.go(0.0, 0.0);
    g.mode = if !again { Mode::Title } else if g.s.stage == "search" { g.resumed = true; Mode::Search } else { Mode::Duel };
    g.wait(0.4).await;
    g.quit = true;
}

// ---- status panel shared by the menu and the soul window ----
fn fill_status(g: &G, w: &mut Tree) {
    let b = |n: i32| if n > 0 { format!("(+{n})") } else if n < 0 { format!("({n})") } else { String::new() };
    let am = duel::soul_bonus(g, "AlcoholMaxBonus") + duel::round_bonus(g, "AlcoholMaxBonus");
    let hl = duel::soul_bonus(g, "HandLimitBonus");
    for (k, v, e) in [("AlcoholMax", duel::row(g, "AlcoholMax"), am), ("LP", g.s.lp, 0), ("InitialHand", duel::first_hand(g), 0), ("HandLimit", duel::row(g, "HandLimit"), hl)] {
        w.text(&format!("{k}ValueText"), &(v + e).to_string()); w.text(&format!("{k}BonusText"), &b(e));
        w.n(&format!("{k}BonusText")).col = Some([0.06, 1.0, 0.42, 1.0]); w.n(&format!("{k}BonusText")).v = ui::Vis::Show;
    }
}
fn soul_list(g: &G) -> Vec<Node> {
    g.s.got.iter().take(14).enumerate().map(|(i, n)| {
        let mut b = part("WB_GameMenu_SoulButton", &format!("soul{i}"));
        let m = g.asset(n)["MenuIconFlipbook"].as_str().unwrap_or("PF_GHOST_A_Menu").to_string();
        b.p["flip"] = Value::from(m);
        if g.s.got.len() > 7 { if let Some(z) = b.find_mut("SizeBox_Root") { z.p["WidthOverride"] = (700.0 / g.s.got.len().min(14) as f64).into() } }
        b
    }).collect()
}
fn soul_icons(g: &G, w: &mut Tree) {
    let t = g.t as f32;
    w.n("SoulPanel").each(&mut |n| if let Some(f) = n.p["flip"].as_str().map(|s| s.to_string()) {
        let sp = g.room.flip_sprite(&f, g.room.frame_of(&f, t, true));
        let o = g.room.flip_box(&f);
        if let Some((tx, p, uv)) = g.room.sprite(&sp) { if let (Some(tx), Some(i)) = (gfx::tex(&tx), n.find_mut("SoulIcon")) {
            // place each flame frame inside the common bounds of all frames
            let (w, h) = if i.rect.w > 1.0 { (i.rect.w, i.rect.h) } else { (96.0, 108.0) };
            let k = (w / (o[2] - o[0])).min(h / (o[1] - o[3]));
            i.part = [((w - (o[2] - o[0]) * k) / 2.0 + (p[0] - o[0]) * k) / w, ((h - (o[1] - o[3]) * k) / 2.0 + (o[1] - p[1]) * k) / h, (p[2] - p[0]) * k / w, (p[1] - p[3]) * k / h];
 let (a, b) = (tx.width(), tx.height()); i.src = Some(Rect::new(uv[0] * a, uv[1] * b, (uv[2] - uv[0]) * a, (uv[3] - uv[1]) * b)); i.tex = Some(tx) } }
    });
}
fn soul_words(g: &G, w: &mut Tree, n: &str) { let a = g.asset(n); let (x, y) = (s(a, "SoulName").to_string(), s(a, "DescriptionSub").to_string()); w.n("SoulPopup").show(true); w.text("SoulPopupNameText", &x); w.text("SoulPopupDescriptionText", &y) }

// ---- pause menu ----
pub async fn game_menu(g: &mut G) {
    let was = std::mem::replace(&mut g.frozen, true);
    g.se("OpenMenu");
    let mut w = Tree::new("WB_GameMenu");
    // the game hides this glass image, so skip it
    w.n("GlassIcon").op = 0.0;
    w.n("SoulPopup").show(false); w.n("BackGuideGlyph").show(false); w.n("KnackNewBadge").show(false);
    for n in ["QuitDialogue", "WB_GameMenu_QuitDialogue", "WB_Setting_Confirm", "WB_MainGame_DialogueText"] { w.n(n).show(false) }
    let sheet = |g: &G, w: &mut Tree| {
        w.text("CoinText", &g.s.coins.to_string());
        w.text("GameLevelRoundText", &format!("{}  {}", ui::trf("#SYS_05BTN_TURN_000", &g.s.level.to_string()), ui::trf("#SYS_05BTN_TURN_010", &g.s.round.to_string())));
        w.text("TurnText", &if g.mode == Mode::Duel { format!("{} {}", ui::tr("#SYS_05BTN_TURN_020"), g.s.turn) } else { String::new() });
        w.text("PlayerLevelText", &g.s.plevel.to_string()); w.text("PlayerLevelMaxText", "/20");
        let nx = need(g, g.s.plevel + 1).max(1);
        w.text("XPText", &if g.s.plevel >= 20 { "MAX".into() } else { format!("{}/{}", g.s.xp.min(nx), nx) });
        w.n("XPBar").k_fill = if g.s.plevel >= 20 { 1.0 } else { g.s.xp as f32 / nx as f32 };
        fill_status(g, w);
        w.n("SoulPanel").ch = soul_list(g);
    };
    sheet(g, &mut w);
    let (mut hot, mut st) = (String::new(), 0.0f32);
    let mut pinned = None;
    loop {
        w.alpha = (st * 6.0).min(1.0);
        soul_icons(g, &mut w);
        g.show(&mut [&mut w]).await;
        st += g.real;
        if g.quit { break }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if g.input.p.released { pinned = None }
        for i in 0..g.s.got.len().min(14) { if w.clicked(&format!("soul{i}")) { pinned = Some(i); g.se("OpenInfoPanel"); } }
        let look = pinned.or((0..g.s.got.len().min(14)).find(|i| hot == format!("soul{i}")));
        match look { Some(i) => { let n = g.s.got[i].clone(); soul_words(g, &mut w, &n) } None => w.n("SoulPopup").show(false) }
        if st < 0.2 { continue }
        if w.clicked("KnackListButton") { g.se("ClickButton"); cards(g).await; st = 0.1 }
        else if w.clicked("SettingButton") { g.se("ClickButton"); settings(g).await; sheet(g, &mut w); st = 0.1 }
        else if w.clicked("TitleButton") { if confirm(g, "#SYS_05BTN_MNU_040").await { g.frozen = false; audio::stop_all(0.6); g.black.go(1.0, 0.5); g.wait(0.55).await; g.mode = Mode::Title; g.quit = true; break } }
        else if w.clicked("QuitButton") { if confirm(g, "#SYS_05BTN_MNU_041").await { g.frozen = false; leave(g, "CS_Menu_Exit").await } }
        else if w.clicked("BackButton") || g.input.back { g.input.back = false; g.se("CancelSelected"); break }
    }
    g.input.tap = false; g.input.act = false; g.input.p.released = false;
    g.pad.clear();
    g.frozen = was;
}
async fn leave(g: &mut G, script: &str) { g.run(script).await; g.wait(1.2).await; crate::exit(0) }

/// Description of a card at each of its four ranks.
fn ranks(g: &G, id: i32) -> Vec<Node> {
    (0..4).map(|l| {
                let mut p = part("WB_KnackList_RankPanel", &format!("rank{l}"));
                let (n, d) = duel::about(g, id, l);
                let have = g.s.rank(id) as usize >= l;
                let set = |p: &mut Node, k: &str, x: String| if let Some(t) = p.find_mut(k) { t.x = x };
                set(&mut p, "NameText", if have { n } else { ui::tr("#SYS_05BTN_MNU_050") }); set(&mut p, "DescriptionText", if have { d } else { ui::tr("#SYS_05BTN_MNU_050") });
                set(&mut p, "RequiredAlcoholText", ui::trf("#SYS_05BTN_MNU_051", &duel::need(g, id, l).to_string()));
                if let Some(b) = p.find_mut("NewBadge") { b.show(false) }
                p
            }).collect()
}
/// The list of cards with their effect at every rank.
async fn cards(g: &mut G) {
    let mut w = Tree::new("WB_KnackList");
    w.n("BackGuideGlyph").show(false);
    let ids: Vec<i32> = (1..=10).collect();
    let known = |g: &G, i: i32| i <= 3 || g.s.rank(i) > 0 || duel::special_cards(g).contains(&i);
    let card = |g: &G, i: i32| { let mut c = part("WB_KnackList_Card", &format!("card{i}")); if let Some(n) = c.find_mut("NewBadge") { n.show(false) } let f = if known(g, i) { duel::face_of(g, i, g.s.rank(i).clamp(0, 3) as usize) } else { "T_CARD_I_99_Background".into() }; if let Some(n) = c.find_mut("CardImage") { n.image(&f) } c };
    w.n("TopRow").ch = ids[..3].iter().map(|i| card(g, *i)).collect(); w.n("BottomRow").ch = ids[3..].iter().map(|i| card(g, *i)).collect();
    let mut open: Option<i32> = None;
    let mut hot = String::new();
    loop {
        w.n("RankDialogDim").show(open.is_some());
        g.show(&mut [&mut w]).await;
        if g.quit { return }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        let back = w.clicked("BackButton") || g.input.back;
        if open.is_some() { if g.input.p.released || back || g.input.tap { g.input.back = false; open = None; w.n("RankPopupOnRight").ch.clear(); w.n("KnackImageOnRight").show(false); g.se("CancelSelected"); } continue }
        if back { g.input.back = false; g.se("CancelSelected"); return }
        for i in &ids { if w.clicked(&format!("card{i}")) {
            if !known(g, *i) { g.se("Error"); continue }
            g.se("OpenInfoPanel");
            open = Some(*i);
            let v = ranks(g, *i);
            w.n("RankPopupOnRight").ch = v;
            let about = g.asset(&format!("DA_SkillItemV2_{i:04}")).clone();
            let f = about["DescriptionImage"].as_str().unwrap_or("").to_string();
            let z = 711.0 * about["DescriptionImageScale"].as_f64().unwrap_or(1.0) as f32;
            let t = w.n("KnackImageOnRight"); t.image(&f); if let Some(b) = &mut t.b { b.w = z; b.h = z } t.show(true);
        } }
    }
}

// ---- settings ----
const LANGS: [(&str, &str); 15] = [("en", "000"), ("ja", "010"), ("zh-hans", "020"), ("zh-hant", "030"), ("ko", "040"), ("ru", "050"), ("fr", "060"), ("de", "070"), ("es", "080"), ("es-419", "090"), ("it", "100"), ("pt-br", "110"), ("pl", "120"), ("tr", "130"), ("th", "140")];
fn lang_buttons() -> Vec<Node> { LANGS.iter().enumerate().map(|(i, (_, k))| { let mut b = part("WB_Setting_ChoiceButtonLang", &format!("lang{i}")); if let Some(t) = b.find_mut("NavText") { t.x = format!("#SYS_05BTN_LNG_{k}"); t.face = Face::Main } b.s.row = i / 4; b.s.col = i % 4; b }).collect() }
fn mark_lang(w: &mut Tree, lang: &str) { for (i, l) in LANGS.iter().enumerate() { let on = l.0 == lang; if let Some(n) = w.n(&format!("lang{i}")).find_mut("SelectedImage") { n.show(on) } } }
/// Every option with a drop-down list: its row and its choices.
const PICKS: [(&str, usize, &[&str]); 14] = [
    ("Row_Quality", 0, &["#SYS_05BTN_SET_075", "#SYS_05BTN_SET_076", "#SYS_05BTN_SET_077"]), ("Row_WindowMode", 0, &["#SYS_05BTN_SET_079", "#PHONE_WIDE"]),
    ("Row_Resolution", 0, &["#PHONE_AUTO", "1080p", "900p", "720p", "540p"]), ("Row_FrameRate", 0, &["#SYS_05BTN_SET_081", "#SYS_05BTN_SET_082", "120 FPS", "#SYS_05BTN_SET_083"]),
    ("Row_SpecialScreenEffect", 0, YES), ("Row_TextSpeed", 0, &["#SYS_05BTN_SET_084", "#SYS_05BTN_SET_085", "#SYS_05BTN_SET_086", "#SYS_05BTN_SET_087"]),
    ("Row_LookInvert", 0, YES), ("Row_KeyboardLayout", 0, YES),
    ("Row_Move", 3, &["#PHONE_STICK", "#PHONE_CROSS"]), ("Row_Back", 3, YES), ("Row_Act", 3, YES), ("Row_Look", 3, YES), ("Row_Shadow", 3, YES), ("Row_Mirror", 3, YES)];
const YES: &[&str] = &["#SYS_05BTN_SET_037", "#SYS_05BTN_SET_038"];
const LINES: [i32; 5] = [0, 1080, 900, 720, 540];
const RATES: [i32; 4] = [30, 60, 120, 0];
const SPEEDS: [f32; 4] = [0.6, 1.0, 1.8, 60.0];
fn picked(m: &Meta, i: usize) -> usize {
    let at = |l: &[i32], v: i32| l.iter().position(|x| *x == v).unwrap_or(0);
    match i { 0 => m.quality as usize, 1 => !m.wide as usize, 2 => at(&LINES, m.lines), 3 => at(&RATES, m.rate), 4 => !m.effects as usize, 5 => SPEEDS.iter().position(|q| *q >= m.text_speed - 0.01).unwrap_or(1), 6 => !m.invert as usize, 7 => !m.fps as usize,
        8 => m.cross as usize, 9 => !m.btn_back as usize, 10 => !m.btn_act as usize, 11 => !m.filter as usize, 12 => !m.shadows as usize, _ => !m.mirror as usize }
}
fn pick(m: &mut Meta, i: usize, k: usize) {
    match i { 0 => m.quality = k as i32, 1 => m.wide = k == 0, 2 => m.lines = LINES[k], 3 => m.rate = RATES[k], 4 => m.effects = k == 0, 5 => m.text_speed = SPEEDS[k], 6 => m.invert = k == 0, 7 => m.fps = k == 0,
        8 => m.cross = k == 1, 9 => m.btn_back = k == 0, 10 => m.btn_act = k == 0, 11 => m.filter = k == 0, 12 => m.shadows = k == 0, _ => m.mirror = k == 0 }
}
/// Resets one tab to the default settings.
fn defaults(m: &Meta, tab: usize) -> Meta {
    let mut m = m.clone();
    match tab {
        0 => { m.quality = Meta::QUALITY as i32; m.wide = Meta::WIDE; m.lines = 0; m.rate = Meta::RATE as i32; m.effects = true; m.text_speed = 1.0; m.look = 1.0; m.invert = false; m.fov = 80.0; m.walk = 1.0; m.fps = true }
        1 => m.vol = [1.0; 4],
        3 => { m.cross = false; m.btn_back = false; m.btn_act = false; m.filter = true; m.shadows = true; m.mirror = true }
        _ => {}
    }
    m
}
/// Greys out a settings button that currently has no effect.
fn wake(w: &mut Tree, n: &str, on: bool) {
    let dark = Some([0.045, 0.04, 0.05, 1.0]);
    if let Some(b) = w.n(n).find_mut("NavButton") { b.off = !on; b.hit = on }
    if let Some(t) = w.n(n).find_mut("NavText") { if t.p["col0"].is_null() { t.p["col0"] = serde_json::json!(t.col) } t.col = if on { serde_json::from_value(t.p["col0"].clone()).unwrap_or(None) } else { dark } }
}
/// Applies the current options.
fn apply(g: &mut G, lang: bool) {
    audio::set_volumes(g.m.vol[0], g.m.vol[1], g.m.vol[2], g.m.vol[3]);
    if lang { let l = g.m.lang.clone(); ui::set_language(&l) }
    if g.control { let f = g.m.fov; g.fov.go(f, 0.0) }
}
/// The game's yes/no dialogue, in front of another window.
async fn ask_over(g: &mut G, under: &mut Tree, text: &str) -> Option<bool> {
    let mut w = Tree::new("WB_Setting_Confirm");
    w.text("MessageText", text);
    g.se("Opendialog");
    let (mut hot, mut s) = (String::new(), 0.0f32);
    loop {
        w.alpha = (s * 6.0).min(1.0);
        g.show(&mut [&mut *under, &mut w]).await;
        s += g.real;
        if g.quit { return None }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if s < 0.2 { continue }
        for (k, v) in [("YesButton", true), ("NoButton", false)] { if w.clicked(k) { g.se("ClickButton"); g.input.tap = false; return Some(v) } }
        if g.input.back { g.input.back = false; g.se("CancelSelected"); return None }
    }
}
/// The game's drop-down list for one option.
fn open_list(m: &Meta, i: usize) -> Tree {
    let mut t = Tree::new("WB_Setting_OptionList");
    t.n("ListRoot").s.an = [0.0, 0.0, 1.0, 0.0]; t.n("ListRoot").s.c = Some([0.0, 0.0, 0.0, PICKS[i].2.len() as f32 * 56.0 + 16.0]); t.n("ListRoot").s.auto = false;
    let now = picked(m, i);
    t.n("ItemPanel").ch = PICKS[i].2.iter().enumerate().map(|(k, x)| {
        let mut b = part("WB_Setting_ChoiceButton", &format!("pick{k}"));
        if let Some(z) = b.find_mut("SizeBox_Root") { if let Some(o) = z.p.as_object_mut() { o.remove("WidthOverride"); } }
        if let Some(n) = b.find_mut("NavText") { n.x = x.to_string(); if k == now { n.col = Some([0.0, 0.8388, 0.2582, 1.0]) } }
        b
    }).collect();
    t
}
pub async fn settings(g: &mut G) {
    let mut w = Tree::new("WB_Setting");
    for n in ["WB_MainGame_DialogueText", "BackGuideGlyph", "WB_Setting_Confirm"] { w.n(n).show(false) }
    // the keyboard layout option is not needed here: this row toggles the FPS counter instead
    if let Some(t) = w.n("Row_KeyboardLayout").find_mut("NavText") { t.x = "#PHONE_FPS".into() }
    const TABS: [&str; 4] = ["TabBasic", "TabSound", "TabLanguage", "TabPhone"];
    // a fourth page in the same style for the phone-only options
    let mut t = w.n("TabLanguage").clone(); t.n = "TabPhone".into(); w.n("UINavSectionsPanel").ch.push(t);
    for t in TABS { w.n(t).each(&mut |n| if n.t == "SizeBox" && n.p["WidthOverride"].as_f64().is_some_and(|v| v > 300.0) { n.p["WidthOverride"] = 300.0.into(); n.p["bOverride_MinDesiredWidth"] = false.into() }) }
    let mut page = w.n("PageBasic").clone();
    page.n = "PagePhone".into();
    for (c, l) in [("ColBasicLeft", [("Row_Move", "PHONE_MOVE"), ("Row_Back", "PHONE_BACK"), ("Row_Act", "PHONE_ACT")]), ("ColBasicRight", [("Row_Look", "PHONE_LOOK"), ("Row_Shadow", "PHONE_SHADOW"), ("Row_Mirror", "PHONE_MIRROR")])] {
        let c = page.find_mut(c).unwrap();
        let row = c.ch.iter().find(|r| r.t == "WB_Setting_OptionRow").cloned().unwrap();
        c.ch = l.iter().map(|(n, k)| { let mut r = row.clone(); r.n = n.to_string(); if let Some(t) = r.find_mut("NavText") { t.x = format!("#{k}") } r }).collect();
    }
    w.n("UINavSwitcher").ch.push(page);
    for (t, k) in TABS.iter().zip(["SYS_05BTN_SET_010", "SYS_05BTN_SET_011", "SYS_05BTN_SET_012", "PHONE_TAB"]) { if let Some(l) = w.n(t).find_mut("Label") { l.x = format!("#{k}") } }
    w.n("LanguageButtonPanel").ch = lang_buttons();
    let rows = [("Row_VolumeMaster", 0.0, 100.0, 5.0), ("Row_VolumeBGM", 0.0, 100.0, 5.0), ("Row_VolumeSE", 0.0, 100.0, 5.0), ("Row_VolumeVoice", 0.0, 100.0, 5.0), ("Row_LookSensitivity", 10.0, 100.0, 10.0), ("Row_SearchFieldOfView", 70.0, 110.0, 5.0), ("Row_SearchMoveSpeed", 50.0, 130.0, 10.0)];
    let (mut tab, mut hot, mut hold) = (0usize, String::new(), None::<usize>);
    let get = |g: &G, i: usize| match i { 0 => g.m.vol[0] * 100.0, 1 => g.m.vol[3] * 100.0, 2 => g.m.vol[1] * 100.0, 3 => g.m.vol[2] * 100.0, 4 => g.m.look * 50.0, 5 => g.m.fov, _ => g.m.walk * 100.0 };
    let put = |g: &mut G, i: usize, v: f32| { match i { 0 => g.m.vol[0] = v / 100.0, 1 => g.m.vol[3] = v / 100.0, 2 => g.m.vol[1] = v / 100.0, 3 => g.m.vol[2] = v / 100.0, 4 => g.m.look = v / 50.0, 5 => g.m.fov = v, _ => g.m.walk = v / 100.0 } apply(g, false) };
    // settings in effect until "Confirm" is pressed
    let mut was = g.m.clone();
    let mut list: Option<(usize, Tree)> = None;
    if let Ok(n) = std::env::var("ASMO_TAB") { let v: Vec<usize> = n.split(',').filter_map(|x| x.parse().ok()).collect(); tab = v[0]; if let Some(i) = v.get(1) { list = Some((*i, open_list(&g.m, *i))) } }
    g.se("OpenInfoPanel");
    loop {
        w.n("UINavSwitcher").idx = tab;
        w.text("DescriptionText", ["#SYS_05BTN_SET_020", "#SYS_05BTN_SET_021", "#SYS_05BTN_SET_022", "#PHONE_TEXT"][tab]);
        for (i, t) in TABS.iter().enumerate() { if let Some(n) = w.n(t).find_mut("SelectedImage") { n.show(i == tab) } }
        for (i, r) in rows.iter().enumerate() { let v = get(g, i); w.text(&format!("{}/NavText", r.0), &format!("{}{}", v.round() as i32, if i == 6 { "%" } else { "" })); w.n(&format!("{}/Slider", r.0)).k_fill = (v - r.1) / (r.2 - r.1); }
        for (i, p) in PICKS.iter().enumerate() { w.text(&format!("{}/ValueText", p.0), p.2[picked(&g.m, i)]) }
        mark_lang(&mut w, &g.m.lang.clone());
        let (new, reset) = (g.m != was, defaults(&g.m, tab) != g.m);
        wake(&mut w, "DecideButton", new); wake(&mut w, "DefaultButton", reset);
        // open the list below its row, or above it when there is no room
        let (a, l) = (&mut w, &mut list);
        // handle taps against the layout of the frame being drawn, not the next one
        let p = g.input.p;
        g.paint(&mut |g, d| {
            let p = g.input.p;
            a.draw(d, if l.is_some() { off() } else { p });
            if let Some((i, t)) = l { let r = a.rect_of(&format!("{}/SizeBox_Root", PICKS[*i].0)); let h = PICKS[*i].2.len() as f32 * 56.0 + 16.0; let y = if r.y + r.h + h > 960.0 { r.y - h - 2.0 } else { r.y + r.h + 2.0 }; t.draw(Rect::new(r.x, y, r.w, h), p) }
        }).await;
        if g.quit { break }
        if let Some((i, t)) = &mut list {
            if t.hot != hot { hot = t.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
            let mut shut = false;
            if let Some(k) = (0..PICKS[*i].2.len()).find(|k| t.clicked(&format!("pick{k}"))) { pick(&mut g.m, *i, k); g.se("ClickButton"); shut = true }
            else if g.input.back || p.released && !p.start.eq(&Vec2::ZERO) { g.input.back = false; g.se("CancelSelected"); shut = true }
            if shut { list = None; apply(g, false) }
            continue
        }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        // sliders
        if tab < 2 { for (i, r) in rows.iter().enumerate() {
            if (i < 4) != (tab == 1) { continue }
            let q = w.rect_of(&format!("{}/Slider", r.0));
            if p.pressed && Rect::new(q.x - 14.0, q.y - 20.0, q.w + 28.0, q.h + 40.0).contains(p.pos) { hold = Some(i) }
            if hold == Some(i) && (p.down || p.released) { let v = r.1 + ((p.pos.x - q.x) / q.w.max(1.0)).clamp(0.0, 1.0) * (r.2 - r.1); let v = (v / r.3).round() * r.3; if (v - get(g, i)).abs() > 0.5 { put(g, i, v); g.se("MoveSlider"); } }
            for (b, s) in [("LeftArrowButton", -1.0), ("RightArrowButton", 1.0)] { if w.clicked(r.0) && w.clicked(b) && hold.is_none() { let v = (get(g, i) + s * r.3).clamp(r.1, r.2); put(g, i, v); g.se("MoveSlider"); } }
        } }
        if !p.down { hold = None }
        for (i, t) in TABS.iter().enumerate() { if w.clicked(t) && tab != i { tab = i; g.se("SwitchTab"); } }
        if let Some(i) = PICKS.iter().position(|q| q.1 == tab && w.clicked(q.0)) {
            g.se("ClickButton");
            list = Some((i, open_list(&g.m, i)));
            continue
        }
        for (i, l) in LANGS.iter().enumerate() { if w.clicked(&format!("lang{i}")) && g.m.lang != l.0 { g.m.lang = l.0.into(); apply(g, true); g.se("ClickButton"); } }
        if w.clicked("DefaultButton") && reset { g.se("ClickButton"); g.m = defaults(&g.m, tab); apply(g, false) }
        if w.clicked("DecideButton") && new { g.se("ClickButton"); g.m.store(); was = g.m.clone() }
        if w.clicked("BackButton") || g.input.back {
            g.input.back = false;
            if new {
                match ask_over(g, &mut w, "#SYS_05BTN_SET_060").await { None => continue, Some(true) => {} Some(false) => { g.m = was.clone(); apply(g, true) } }
            } else { g.se("CancelSelected"); }
            break
        }
    }
    apply(g, false);
    g.m.store();
}

// ---- notes ----
async fn tips(g: &mut G) {
    let ids: Vec<(String, String)> = g.asset("DA_Tips")["Entries"].as_array().into_iter().flatten().map(|e| (s(e, "ID").to_string(), s(e, "TextKey").to_string())).collect();
    let mut w = Tree::new("WB_TipsList");
    w.n("BackGuideGlyph").show(false);
    let pages = ids.len().div_ceil(18).max(1);
    let (mut page, mut hot, mut fill) = (0usize, String::new(), true);
    loop {
        if fill {
            w.n("EntryGrid").ch = ids.iter().enumerate().skip(page * 18).take(18).map(|(i, (id, k))| {
                let mut e = part("WB_TipsList_Entry", &format!("tip{i}"));
                e.s.row = (i % 18) / 3; e.s.col = i % 3;
                let have = g.m.tips.contains(id);
                let seen = g.m.seen.iter().any(|x| x == id);
                if let Some(t) = e.find_mut("EntryText") { t.x = if have { format!("#{k}_TITLE") } else { "？？？？？".into() }; if ui::tr(&t.x).chars().count() > 22 { t.fs = 22.0 } }
                if let Some(t) = e.find_mut("NewBadge") { t.show(have && !seen) }
                e
            }).collect();
            w.text("PageText", &format!("{} / {}", page + 1, pages));
            for n in ["PreviousPageButton", "NextPageButton", "PageText"] { w.n(n).show(pages > 1) }
            fill = false;
        }
        g.show(&mut [&mut w]).await;
        if g.quit { return }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if w.clicked("PreviousPageButton") { page = (page + pages - 1) % pages; fill = true; g.se("SwitchTab"); }
        if w.clicked("NextPageButton") { page = (page + 1) % pages; fill = true; g.se("SwitchTab"); }
        if w.clicked("BackButton") || g.input.back { g.input.back = false; g.se("CancelSelected"); return }
        for (i, (id, k)) in ids.iter().enumerate() { if w.clicked(&format!("tip{i}")) { if g.m.tips.contains(id) { g.se("Memo_Open"); g.m.see(id); note(g, &format!("#{k}_TITLE"), &format!("#{k}_TEXT"), "").await; fill = true } else { g.se("Error"); } break } }
    }
}

// ---- credits ----
fn roll(g: &G, table: &str, d: Rect, area: Rect, y0: f32) -> f32 {
    let rows = &g.db["tables"][table];
    let (px, lh) = (30.0, 52.0);
    let mut y = area.y + y0;
    for (_, r) in rows.as_object().into_iter().flatten() {
        if y > area.y - lh && y < area.y + area.h {
            let a = ((y - area.y) / 60.0).clamp(0.0, 1.0) * ((area.y + area.h - y - lh * 0.4) / 60.0).clamp(0.0, 1.0);
            let c = Color::new(1.0, 1.0, 1.0, a);
            let (l, m, q) = (s(r, "Left"), s(r, "Center"), s(r, "Right"));
            let x = area.x + area.w / 2.0;
            if !l.is_empty() { gfx::text(l, x - 40.0 - gfx::width(l, Face::Main, px), y, Face::Main, px, Color::new(0.75, 0.72, 0.76, a), None) }
            if !q.is_empty() { gfx::text(q, x + 40.0, y, Face::Main, px, c, None) }
            if !m.is_empty() { let z = 38.0; gfx::text(m, x - gfx::width(m, Face::Main, z) / 2.0, y - 6.0, Face::Main, z, Color::new(1.0, 0.35, 0.5, a), None) }
        }
        y += lh;
    }
    let _ = d;
    y - area.y - y0
}
async fn credits(g: &mut G) {
    g.se("Opendialog");
    let mut w = Tree::new("WB_Credits");
    w.n("BackGuideGlyph").show(false);
    let (mut y, mut all, mut grip, mut bar) = (0.0f32, 1.0f32, false, false);
    let (mut rail, mut most) = (Rect::default(), 1.0f32);
    loop {
        let m = &mut w;
        let mut area = Rect::new(0.0, 0.0, 1.0, 1.0);
        let yy = y;
        g.paint(&mut |g, d| { m.n("ScrollBar").k_fill = yy / most.max(1.0); let p = g.input.p; m.draw(d, p); let r = m.rect_of("RollArea"); area = r; rail = m.rect_of("ScrollBar"); all = roll(g, "DT_StaffRoll", d, r, -yy) }).await;
        if g.quit { return }
        let max = (all - area.h).max(0.0); most = max;
        let p = g.input.p;
        if p.pressed { grip = area.contains(p.pos); bar = Rect::new(rail.x - 24.0, rail.y, rail.w + 48.0, rail.h).contains(p.pos) }
        if !p.down { bar = false }
        if bar { y = (p.pos.y - rail.y - 20.0) / (rail.h - 40.0).max(1.0) * max }
        if grip && p.down { y -= p.pos.y - g.last_pos.y }
        y -= mouse_wheel().1.signum() * if mouse_wheel().1 != 0.0 { 104.0 } else { 0.0 };
        if w.over.iter().any(|o| o.contains("ScrollUp")) && p.down { y -= 900.0 * g.dt }
        if w.over.iter().any(|o| o.contains("ScrollDown")) && p.down { y += 900.0 * g.dt }
        y = y.clamp(0.0, max);
        if w.clicked("BackButton") || g.input.back { g.input.back = false; g.se("CancelSelected"); return }
    }
}
/// The credits roll at the end of the story.
async fn staff_roll(g: &mut G, table: &str) {
    let mut a = Tw::new(0.0); a.go(1.0, 1.0);
    let mut y = -1080.0f32;
    let mut all = 1e6f32;
    g.skip = false;
    while y < all && !g.quit {
        g.paint(&mut |g, d| { draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, a.v)); all = roll(g, table, d, d, -y) }).await;
        a.step(g.dt);
        y += g.dt * if g.input.p.down || is_key_down(KeyCode::Space) { 520.0 } else { 78.0 };
        if g.input.back { g.input.back = false; break }
    }
}

// ---- screens before the title ----
pub async fn boot(g: &mut G) {
    g.black.go(0.0, 0.0);
    if !g.m.lang_set { languages(g).await }
    let l = match g.m.lang.as_str() { "ja" => "JP", "zh-hans" | "zh-hant" => "SC", _ => "EN" };
    let mut v = Video::open(&format!("T_PRERENDER_OP_{l}"), false, true);
    let mut w = Tree::new("WB_Boot");
    w.text("SkipButton/LabelText", "#SYS_05BTN_EVT_000");
    for n in ["Fam", "Attention", "AA_logo"] { w.n(n).show(false) }
    let mut t = 0.0f32;
    while !v.ended && t < 60.0 && !g.quit {
        v.update(g.dt as f64);
        let (m, f) = (&mut w, &v);
        g.paint(&mut |g, d| { draw_rectangle(0.0, 0.0, d.w, d.h, BLACK); if f.ready() { gfx::film(f, gfx::contain(f.w as f32, f.h as f32, d), false, WHITE) } m.n("black").show(false); let p = g.input.p; m.draw(d, p) }).await;
        t += g.dt;
        if t > 0.4 && (w.clicked("SkipButton") || g.input.back || is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter)) { g.input.back = false; break }
    }
    drop(v);
    notice(g).await
}
/// The notice of the bar, with the hostess beside it.
pub async fn notice(g: &mut G) {
    let fam = Rc::new(RefCell::new(Video::open("T_FAM_STANDBY_A_TYPEC_07", true, false)));
    let mut w = Tree::new("WB_Boot");
    w.n("SkipButton").show(false); w.n("Attention").op = 1.0; w.n("AA_logo").show(false);
    let f = w.n("Fam"); f.op = 1.0; f.film = Some(fam.clone()); f.key = true;
    let mut t = 0.0f32;
    while t < 7.0 && !g.quit {
        fam.borrow_mut().update(g.dt as f64);
        let a = (t * 1.6).min(1.0) * ((7.0 - t) * 2.0).min(1.0);
        w.n("Attention").op = a; w.n("Fam").op = a;
        g.show(&mut [&mut w]).await;
        t += g.dt;
        if t > 0.8 && t < 6.5 && g.input.tap { t = 6.5 }
    }
}
async fn languages(g: &mut G) {
    let fam = Rc::new(RefCell::new(Video::open("T_FAM_STANDBY_A_TYPEC_07", true, false)));
    let mut w = Tree::new("WB_LanguageSelect");
    w.n("LanguageButtonBox").ch = lang_buttons();
    let f = w.n("Fam"); f.film = Some(fam.clone()); f.key = true;
    loop {
        fam.borrow_mut().update(g.dt as f64);
        mark_lang(&mut w, &g.m.lang.clone());
        g.show(&mut [&mut w]).await;
        for (i, l) in LANGS.iter().enumerate() { if w.clicked(&format!("lang{i}")) { g.m.lang = l.0.into(); ui::set_language(l.0); g.se("ClickButton"); } }
        if w.clicked("DecideButton") || is_key_pressed(KeyCode::Enter) || g.quit { g.se("ClickButton"); g.m.lang_set = true; g.m.store(); return }
    }
}

// ---- title ----
async fn difficulty(g: &mut G, old: &Save) -> Option<bool> {
    let mut w = Tree::new("WB_DifficultySelect");
    w.n("BackGuideGlyph").show(false); w.n("HelpButton").show(false); w.n("WB_Coin/HelpButton").show(false);
    for (c, k) in [("Card_Normal", "01"), ("Card_Hard", "02")] { w.text(&format!("{c}/Text_Title"), &format!("#SYS_SELECT_DIFFICULTY_{k}_TITLE")); w.text(&format!("{c}/Text_Description"), &format!("#SYS_SELECT_DIFFICULTY_{k}_TEXT")); }
    let lv = old.plevel.max(1);
    let nx = need(g, lv + 1).max(1);
    w.text("WB_Coin/Money_text", &if old.on { old.coins } else { 100 }.to_string());
    w.text("Text_CurrentLevel", &lv.to_string()); w.text("Text_MaxLevel", "20"); w.text("Text_CurrentXP", &old.xp.to_string()); w.text("Text_NextXP", &nx.to_string());
    if let Some(b) = w.n("WB_GameOver_Gauge").find_mut("ProgressBar") { b.k_fill = old.xp as f32 / nx as f32 }
    for (k, v) in ["Text_AlcoholMax", "Text_LP", "Text_InitialHandCount", "Text_HandLimit"].iter().zip(status(g, lv)) { w.text(k, &v.1.to_string()) }
    let mut hard = false;
    g.se("Opendialog");
    loop {
        w.n("Card_Normal/Image_Check").show(!hard); w.n("Card_Hard/Image_Check").show(hard);
        let k = until_once(g, &mut w).await;
        if g.quit { return None }
        if w.clicked("Card_Normal") { hard = false; g.se("CheckButton"); }
        if w.clicked("Card_Hard") { hard = true; g.se("CheckButton"); }
        if w.clicked("YesButton") || k { g.se("ClickButton"); return Some(hard) }
        if w.clicked("NoButton") || g.input.back { g.input.back = false; g.se("CancelSelected"); return None }
    }
}
async fn until_once(g: &mut G, w: &mut Tree) -> bool { g.show(&mut [w]).await; is_key_pressed(KeyCode::Enter) }

pub async fn title(g: &mut G) {
    g.changed = false; g.resumed = false; g.hud = false; g.control = false; g.coin_ui = false; g.frozen = false;
    g.comic.on = false; g.ending = None; g.talk.on = false; g.screen = None; g.screen_img = None; g.screen_flip = None; g.death = None; g.drunk_on = false;
    g.white.go(0.0, 0.0); g.fam_side = None; g.hands.on = false; g.belt.1 = 0.0; g.guide.clear(); g.skip = false; g.abyss = false; g.flies_on = false; g.flies.clear(); g.noise = 0.0; g.actors.clear();
    g.black.go(0.0, 0.0);
    audio::stop_all(0.4);
    audio::bgm("bgm010", 1.0, 0.4, true); audio::bgm_volume(1.0, 0.2);
    let film = Rc::new(RefCell::new(Video::open("T_PRERENDER_TITLE", true, false)));
    let mut w = Tree::new("WB_Title");
    let m = w.n("Movie"); m.film = Some(film.clone());
    for n in ["Version", "WB_MainGame_DialogueText", "Black", "VerticalBox_1/Button_Discord", "Button_Twitter", "Overlay_Issue", "Box_StreamGuide"] { w.n(n).show(false) }
    let mut old = Save::load();
    let (mut hot, mut st) = (String::new(), 0.0f32);
    let all = g.m.endings.contains(&10);
    if let Some(t) = w.n("Button_DeleteSaveGame").find_mut("NavText") { t.fs = 20.0 }
    w.n("Button_Challenge").show(all);
    w.n("ChallengeNewBadge").show(all && !g.m.seen.iter().any(|x| x == "challenge"));
    loop {
        w.n("Button_Continue").off = !old.on; w.n("Button_DeleteSaveGame").off = !old.on;
        for n in ["Button_Continue", "Button_DeleteSaveGame"] { let o = !old.on; if let Some(b) = w.n(n).find_mut("NavButton") { b.off = o } }
        film.borrow_mut().update(g.dt as f64);
        w.alpha = (st * 2.0).min(1.0);
        g.show(&mut [&mut w]).await;
        st += g.dt;
        g.quit = false;
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if st < 0.4 { continue }
        let (new, dare) = (w.clicked("Button_NewGame"), w.clicked("Button_Challenge"));
        if new || dare {
            g.se("ClickButton");
            if old.on && !confirm(g, if dare { "#SYS_05BTN_TTL_081" } else { "#SYS_05BTN_TTL_080" }).await { continue }
            let hard = match difficulty(g, &old).await { Some(h) => h, None => continue };
            let mut s = Save::fresh(hard, dare);
            if old.on { s.plevel = old.plevel; s.xp = old.xp; s.xp_was = old.xp; if !dare { s.coins = old.coins.max(100) } }
            Save::forget();
            g.s = s;
            g.s.lp = duel::row(g, "LP");
            if dare { g.m.see("challenge"); }
            g.s.store();
            g.event_flags.clear();
            audio::stop_kind(Kind::Bgm, 0.6);
            g.side("CS_Title_NewGame");
            door(g).await;
            g.mode = Mode::Duel; g.changed = true;
            g.fresh = true;
            return;
        }
        if w.clicked("Button_Continue") && old.on {
            g.se("ClickButton");
            g.s = old.clone().resume();
            if g.s.lp <= 0 { g.s.lp = duel::row(g, "LP") }
            g.event_flags.clear();
            g.side("CS_Title_Continue");
            door(g).await;
            g.resumed = g.s.stage == "search";
            g.mode = if g.resumed { Mode::Search } else { Mode::Duel };
            g.changed = true;
            return;
        }
        if w.clicked("Button_Setting") { g.se("ClickButton"); settings(g).await; st = 0.3 }
        if w.clicked("Button_Credits") { g.se("ClickButton"); credits(g).await; st = 0.3 }
        if w.clicked("Button_DeleteSaveGame") && old.on { if confirm(g, "#SYS_05BTN_TTL_071").await { crate::fs::write_save("run.json", &Value::Null); Save::forget(); old = Save::default() } st = 0.3 }
        if w.clicked("Button_Exit") || g.input.back { g.input.back = false; if confirm(g, "#SYS_05BTN_TTL_090").await { leave(g, "CS_Title_Exit").await } st = 0.3 }
    }
}
/// Opening animation of the bar's door.
async fn door(g: &mut G) {
    g.screen = Some(Rc::new(RefCell::new(Video::open("T_PRERENDER_DOOR_OPEN", false, true)))); g.screen_key = false; g.screen_keep = true;
    let mut t = 0.0;
    loop {
        g.frame().await; t += g.dt;
        let e = g.screen.as_ref().map(|v| v.borrow().ended).unwrap_or(true);
        if e || t > 12.0 || t > 1.0 && g.input.tap { break }
    }
    g.black.go(1.0, 0.0);
    while g.talk.on && t < 9.0 && !g.input.tap { g.frame().await; t += g.dt }
    g.talk.on = false; g.fam_side = None;
    g.screen = None; g.screen_keep = false;
}

// ---- script commands that wait for the player ----
async fn choose(g: &mut G, c: &Value) -> i32 {
    let list: Vec<String> = c["Choices"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
    let helps: Vec<bool> = (0..list.len()).map(|i| c["Help"][i] == "BarDrink").collect();
    let mut w = Tree::new("WB_ChoiseSimple");
    w.n("ChoicePanel").ch = list.iter().enumerate().map(|(i, t)| { let mut b = part("WB_ChoiseSimpleButton", &format!("pick{}", i + 1)); if let Some(x) = b.find_mut("NavText") { x.x = t.clone() } b.s.pad = [0.0, 0.0, 0.0, 22.0]; b }).collect();
    let mut q = Tree::new("WB_Guide_Button");
    let (mut hot, mut s) = (String::new(), 0.0f32);
    loop {
        w.alpha = (s * 5.0).min(1.0);
        let (a, b) = (&mut w, &mut q);
        let mut ask = false;
        g.paint(&mut |g, d| {
            let p = g.input.p;
            a.draw(d, p);
            if let Some(i) = helps.iter().position(|h| *h) { let r = a.rect_of(&format!("pick{}", i + 1)); b.draw(Rect::new(r.x + r.w + 14.0, r.y + r.h / 2.0 - 36.0, 72.0, 72.0), p); ask = b.clicked("OpenButton") }
        }).await;
        s += g.dt;
        if g.quit { return 1 }
        if ask { help(g, "HELP_050").await; continue }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if s < 0.3 { continue }
        for i in 1..=list.len() { if w.clicked(&format!("pick{i}")) { g.se("ClickButton"); g.input.tap = false; return i as i32 } }
    }
}
/// Waits for the end of a spoken line, then for a tap.
async fn listen(g: &mut G) {
    g.frame().await;
    loop {
        if g.quit || g.skip { return }
        if g.input.tap && !skip_hit(g) { if g.talk.shown < g.talk.total as f32 { g.talk.shown = g.talk.total as f32 } else { g.se("TextNext"); return } }
        g.frame().await;
    }
}
async fn soul_offer(g: &mut G) -> i32 {
    let a = g.asset(&g.soul).clone();
    let cost = a["RequiredCoin"].as_i64().unwrap_or(0) as i32;
    let mut w = Tree::new("WB_CommonDialogue_ForSearch");
    w.n("SoulKnackHelpButton").show(false);
    w.text("Text_Heading", s(&a, "SoulName")); w.text("Text_Sub", s(&a, "DescriptionSub"));
    let yes = a["ChoiceAcceptText"].as_str().unwrap_or("#SYS_05BTN_DRK_SOUL_000").to_string();
    let no = a["ChoiceRejectText"].as_str().unwrap_or("#SYS_05BTN_DRK_SOUL_010").to_string();
    // a soul that teaches a card can explain it
    let e = &a["AcquireEffect"];
    let card = e["RankUpSkillItems"][0].as_str().or(e["UnlockDrinks"][0].as_str().and_then(|d| g.asset(d)["AdditionalSpecialSkill"].as_str())).and_then(|s| s.rsplit('_').next()).and_then(|s| s.parse::<i32>().ok());
    w.n("SoulKnackHelpButton").show(card.is_some());
    g.coin_ui = true;
    let r = loop {
        let m = &mut w;
        let mut t = 0.0f32;
        let yes_hand = duel::hands_choice(g, &no, None, &yes, (cost > 0).then_some(cost), true, false, &mut |g, d| {
            m.alpha = (t * 4.0).min(1.0); t += g.dt;
            let p = g.input.p; m.draw(d, p);
            if m.clicked("SoulKnackHelpButton") { g.ask = card.map(|c| format!("card{c}")) }
        }).await;
        if g.quit { break 2 }
        if yes_hand && g.s.coins < cost { g.se("Error"); continue }
        break if yes_hand { 1 } else { 2 }
    };
    g.coin_ui = false;
    r
}
async fn soul_result(g: &mut G) {
    let n = g.soul.clone();
    let mut w = Tree::new("WB_SoulResult");
    // show only the new soul's text and the button: no player stats, no list of souls
    w.n("StatusSize").show(false); w.n("SoulPanel").show(false);
    soul_words(g, &mut w, &n);
    w.n("SoulPopup").s.c = Some([0.0, 500.0, 854.0, 200.0]);
    if let Some(c) = &mut w.n("PanelOverlay").s.c { c[1] += 80.0 }
    w.n("SoulPopup").s.an = [0.5, 0.0, 0.5, 0.0];
    let (mut hot, mut t) = (String::new(), 0.0f32);
    g.se("OpenInfoPanel");
    loop {
        w.alpha = (t * 5.0).min(1.0);
        g.show(&mut [&mut w]).await;
        t += g.dt;
        if g.quit { return }
        if w.hot != hot { hot = w.hot.clone(); if !hot.is_empty() { g.se("FocusButton"); } }
        if t > 0.3 && (w.clicked("OkButton") || g.input.back || is_key_pressed(KeyCode::Enter)) { g.input.back = false; g.se("ClickButton"); return }
    }
}
async fn pick_keys(g: &mut G, c: &Value) {
    let items = c["Items"].as_array().cloned().unwrap_or_default();
    let f = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    let spot = |i: &Value| vec3(f(&i["Location"]["X"]), f(&i["Location"]["Y"]), f(&i["Location"]["Z"]));
    let (drop, time) = (f(&c["DropHeight"]), f(&c["DropTime"]).max(0.05));
    // they drop onto the counter
    for i in &items {
        let (n, id) = (s(i, "Name").to_string(), s(i, "KeyItemID"));
        let tex = match id { "KEY_GOLD" => "T_KEY_I_01_GoldKey", "KEY_SILVER" => "T_KEY_I_00_SilverKey", _ => "T_KEY_I_02_AureaKey" };
        let k = 17.0 * i["Scale"].as_f64().unwrap_or(1.0) as f32;
        let to = spot(i);
        let from = if c["AppearStyle"] == "Drop" { to + vec3(0.0, 0.0, drop) } else { to };
        let mut t = 0.0f32;
        while t < time && !g.quit { let q = (t / time).powi(2); g.actors.insert(n.clone(), (tex.into(), Mat4::from_translation(from.lerp(to, q)) * Mat4::from_scale(vec3(k, 1.0, k)), 1.0, 0.0)); g.frame().await; t += g.dt }
        g.actors.insert(n, (tex.into(), Mat4::from_translation(to) * Mat4::from_scale(vec3(k, 1.0, k)), 1.0, 0.0));
        g.se(s(c, "DropSE")); g.shake = (0.15, 0.8);
    }
    let mut left = items.clone();
    let mut idle = 0.0f32;
    while !left.is_empty() && !g.quit {
        let mut at = vec![];
        let l = &left;
        g.paint(&mut |g, d| { for i in l { if let Some(p) = g.cam.project(spot(i), d.w / d.h) { let v = vec2(p.x * d.w, p.y * d.h); let r = 95.0 + 8.0 * (g.t as f32 * 4.0).sin(); draw_circle_lines(v.x, v.y, r, 4.0, Color::new(1.0, 0.9, 0.6, 0.55)); at.push(v) } else { at.push(vec2(d.w / 2.0, d.h / 2.0)) } } }).await;
        idle += g.dt;
        g.notes.mark = at.first().copied();
        let p = g.input.p;
        let hit = if p.released { at.iter().position(|v| v.distance(p.pos) < 170.0) } else if g.input.tap && idle > 0.4 && !p.released { Some(0) } else { None };
        if let Some(i) = hit { let k = left.remove(i); g.se(s(c, "PickSE")); search::give_key(g, s(&k, "KeyItemID")); if items.len() > 1 { g.actors.remove(s(&k, "Name")); } }
    }
    g.notes.mark = None;
}
/// Walks through the entrance up to the stool.
async fn walk_in(g: &mut G) {
    g.control = true;
    let (mut far, mut foot) = (0.0f32, false);
    while !g.quit {
        let m = search::walk(g);
        far += m;
        if m > 0.0 && !g.guide.is_empty() && far > 20.0 { g.guide.clear() }
        if far > crate::search::STEP { far = 0.0; foot = !foot; g.se(if foot { "Footstep_Bar_L" } else { "Footstep_Bar_R" }); }
        if g.pos.truncate().distance(vec2(6.0, 2.0)) < 80.0 { break }
        g.paint(&mut |g, _| crate::pad::draw(g, false)).await;
        if poll(g).await { continue }
    }
    g.control = false; g.guide.clear();
}
/// Waking up at the sink after a defeat.
async fn sick(g: &mut G) {
    g.rot.go(vec3(-52.0, 0.0, 0.0), 0.0); g.vig.go(1.0, 0.0);
    g.se("PlayerVomit_Toilet");
    g.black.go(0.0, 0.8);
    g.shake = (2.2, 1.6);
    g.wait(2.7).await;
    g.rot.go(Vec3::ZERO, 1.1); g.vig.go(0.4, 1.0);
    g.wait(1.3).await;
    g.black.go(1.0, 0.3); g.wait(0.35).await;
}

pub async fn block(g: &mut G, vm: &mut Vm, c: &Value) -> i32 {
    let k = s(c, "c").to_string();
    let quick = g.skip && matches!(k.as_str(), "ShowTutorial" | "PlaySkillMovie" | "PlayFamKnackCutIn" | "PlaySequence" | "ShowDeathCall");
    if quick { return -1 }
    if matches!(k.as_str(), "WaitChoice" | "WaitChoiceWithHelp" | "WaitConfirm" | "WaitPickKeyItems" | "ShowItemGet" | "WaitEvent" | "ShowGrowthScreen" | "ShowGrowthScreenLeftOnly") { g.skip = false }
    match k.as_str() {
        "WaitChoice" | "WaitChoiceWithHelp" => return choose(g, c).await,
        "WaitConfirm" => return if confirm(g, s(c, "Message")).await { 1 } else { 2 },
        "ShowItemGet" => {
            let mut w = Tree::new("WB_ItemGet");
            w.text("Text_Heading", s(c, "Title")); w.text("Text_Sub", s(c, "Text")); w.n("SoulKnackHelpButton").show(false);
            if let Some(t) = gfx::tex(s(c, "Image")) { let i = w.n("Image_Item"); i.image(s(c, "Image")); if let Some(b) = &mut i.b { b.w = t.width(); b.h = t.height() } }
            until(g, &mut w, &["OkButton"], true).await;
        }
        "ShowTutorial" => note(g, s(c, "Title"), s(c, "Text"), "").await,
        "ShowLevelUp" => { let b = g.black.v; g.black.go(1.0, 0.0); if g.s.xp != g.s.xp_was { levels(g, None).await; } g.black.go(b, 0.0) }
        "ShowGrowthScreen" => { let t = c["RetryText"].as_str().unwrap_or("#SYS_05BTN_END_010").to_string(); growth(g, &t, false).await }
        "ShowGrowthScreenLeftOnly" => growth(g, "#SYS_05BTN_END_010", true).await,
        // the scripts get the drink in the chosen glass, the duel reads its place
        "WaitSelectGlass" => { let i = duel::choose_glass(g, false, false).await.unwrap_or(0); g.picked = i; return g.glasses.get(i).map(|x| x.drink as i32).unwrap_or(1) }
        "PlaySkillMovie" => { let a: Vec<(String, i64)> = vm.args.iter().map(|(k, v)| (k.clone(), *v)).collect(); let a: Vec<(&str, i64)> = a.iter().map(|(k, v)| (k.as_str(), *v)).collect(); let (m, q) = (s(c, "Movie").to_string(), s(c, "Script").to_string()); skill_movie(g, &m, &q, &a).await }
        "PlayStaffRoll" => staff_roll(g, "DT_StaffRoll_Ending").await,
        "ShowDeathCall" => { g.se(s(c, "Sound")); g.death = Some((s(c, "Text").into(), 0.0)) }
        "HideDeathCall" => g.death = None,
        "WaitPickKeyItems" => pick_keys(g, c).await,
        "ShowTipsList" => tips(g).await,
        "ShowRabbitMemo" => if let Some(id) = g.memo.take() {
            if !g.m.tips.contains(&id) { g.m.tips.push(id.clone()); g.m.see(&id); g.m.store() }
            let k = g.asset("DA_Tips")["Entries"].as_array().into_iter().flatten().find(|e| s(e, "ID") == id).map(|e| s(e, "TextKey").to_string()).unwrap_or_default();
            note(g, &format!("#{k}_TITLE"), &format!("#{k}_TEXT"), "").await
        },
        "ShowSoulResult" => soul_result(g).await,
        "PlayFamKnackCutIn" => {
            let cat = g.event_flags.iter().find_map(|f| f.strip_prefix("cut").map(|s| s.to_string())).unwrap_or("Rule".into());
            let n = g.asset(s(c, "Table"))["Flipbooks"].as_array().into_iter().flatten().find(|q| q[0] == cat.as_str()).and_then(|q| q[1].as_str()).unwrap_or("PF_FAM_KNACK_TYPE-RULE").to_string();
            let (a, b) = g.room.flip_len(&n);
            g.screen_flip = Some((n, 0.0, -100.0, false));
            g.wait((a as f32 / b.max(1.0)).min(5.0)).await;
            g.screen_flip = None;
        }
        "WaitEvent" => walk_in(g).await,
        "ChoiceDialogue" => { let t = s(g.asset(&g.soul), "DescriptionMain").to_string(); g.say(&t, false, Some("TextType_SOUL"), 0.0, 1.0) }
        "AcceptDialogue" => { let t = s(g.asset(&g.soul), "AcceptDescription").to_string(); if !t.is_empty() { g.say(&t, false, Some("TextType_SOUL"), 0.0, 1.0); listen(g).await } }
        "PlaySequence" => sick(g).await,
        "CallFunction" => match s(c, "FunctionName") {
            "ShowChoiseWidget" => return soul_offer(g).await,
            "StopSoulLoopSE" => { for n in ["soul", "aura"] { if let Some(i) = g.se.get(n) { audio::stop(*i, 0.4) } } }
            "HideSoul" | "PlayVanish" => search::vanish(g),
            "ShowCoinPanel" => g.coin_ui = true,
            "HideCoinPanel" => g.coin_ui = false,
            _ => {}
        },
        _ => {}
    }
    -1
}
/// Large text after the fall down the stairs.
pub fn draw_death(g: &G, d: Rect) {
    let Some((t, at)) = &g.death else { return };
    let words = ui::tr(t);
    let px = 150.0;
    let a = (at * 0.9).min(1.0);
    draw_rectangle(0.0, 0.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, 1.0));
    let w = gfx::width(&words, Face::Heading, px);
    let k = (d.w * 0.86 / w.max(1.0)).min(1.0);
    gfx::text(&words, (d.w - w * k) / 2.0, d.h / 2.0 - px * k * 0.6, Face::Heading, px * k, Color::new(0.75, 0.02, 0.1, a), None);
}
/// Opens one screen by name (used for tests).
pub async fn show_one(g: &mut G, n: &str) -> bool {
    match n {
        "menu" => game_menu(g).await, "cards" => cards(g).await, "settings" => settings(g).await, "tips" => tips(g).await, "credits" => credits(g).await,
        "languages" => languages(g).await, "difficulty" => { let o = Save::default(); difficulty(g, &o).await; } "boot" => boot(g).await, "hand" => hand_check(g).await,
        "growth" => growth(g, "", false).await, "help" => { help(g, "HELP_010").await } "soul" => { g.soul = "DA_Soul_Unique_Pride01".into(); soul_result(g).await }
        _ => return false,
    }
    true
}
