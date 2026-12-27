// SPDX-License-Identifier: GPL-3.0-only
//! Interpreter for the game's story scripts.
use crate::audio::{self, Kind};
use crate::game::{Glass, Mode, Tw, G};
use crate::ui;
use crate::video::Video;
use crate::{duel, menus};
use macroquad::prelude::*;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

struct Fr { list: Rc<Vec<Value>>, i: usize }
pub struct Vm { st: Vec<Fr>, pub args: HashMap<String, i64>, pub result: i32, wait: f32, talk: bool, movie_t: f64, start: f64 }
enum Act { Go, Wait(f32), Talk, Tap, Film, Block(Value) }

fn list(v: &Value) -> Rc<Vec<Value>> { Rc::new(v.as_array().cloned().unwrap_or_default()) }
fn f(v: &Value, k: &str, d: f32) -> f32 { v[k].as_f64().map(|x| x as f32).unwrap_or(d) }
fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn waits(v: &Value) -> bool { v["Wait"] != false }
fn vec(v: &Value) -> Vec3 { vec3(f(v, "X", 0.0), f(v, "Y", 0.0), f(v, "Z", 0.0)) }
fn tag(v: &Value) -> String { v.as_str().map(|s| s.to_string()).or(v["TagName"].as_str().map(|s| s.to_string())).unwrap_or_default() }

impl Vm {
    pub fn new(v: &Value) -> Vm { Vm { st: vec![Fr { list: list(v), i: 0 }], args: HashMap::new(), result: 1, wait: 0.0, talk: false, movie_t: 0.0, start: -1.0 } }
    fn push(&mut self, v: &Value) { if v.as_array().is_some_and(|a| !a.is_empty()) { self.st.push(Fr { list: list(v), i: 0 }) } }
    fn test(&self, g: &G, l: &Value) -> bool { l.as_array().into_iter().flatten().all(|c| self.cond(g, c) != (c["bNegate"] == true)) }
    fn cond(&self, g: &G, c: &Value) -> bool {
        let cmp = |a: f64, d: f64| { let b = c["Value"].as_f64().unwrap_or(d); match c["Op"].as_str().unwrap_or("Equal") { "GreaterOrEqual" => a >= b, "LessOrEqual" => a <= b, "Greater" => a > b, "Less" => a < b, "NotEqual" => a != b, _ => (a - b).abs() < 0.5 } };
        let st = &g.s;
        let over = st.fam_alcohol >= st.fam_max + 10;
        match s(c, "c") {
            "ResultIndex" => cmp(self.result as f64, 1.0),
            "ArgInt" => cmp(*self.args.get(s(c, "Key")).unwrap_or(&0) as f64, 0.0),
            "ArgBool" => self.args.get(s(c, "Key")).copied().unwrap_or(0) != 0,
            "GameLevel" => cmp(st.level as f64, 1.0),
            "CurrentPhase" => cmp(g.phase as f64, 1.0),
            "ChallengeMode" => st.level == 5,
            "BarDrinkUsed" => st.bar_drink,
            "FamTableLevel" => cmp(g.table_level() as f64, 1.0),
            "DemoBuild" => false,
            "TipAcquired" => g.m.tips.iter().any(|t| t == s(c, "ID")),
            "KeyItemsReturnOnWin" => duel::keys_return(g),
            "KeyItemSpitOnWin" => duel::fragment_on_win(g),
            "HasKey" => st.has(s(c, "KeyItemID")),
            "EverAcquiredKey" => st.ever_keys.iter().any(|k| k == s(c, "KeyItemID")),
            "EndingReachedThisRun" => g.event_flags.contains(&format!("end{}", c["EndingID"].as_i64().unwrap_or(0))),
            "EndingAchieved" => g.m.endings.contains(&(c["EndingID"].as_i64().unwrap_or(0) as i32)),
            "FamInRoom" => st.in_room,
            "FamOverkill" => over,
            "RemainLife" => cmp(st.lp as f64, 1.0),
            "FamRetreatOnWin" => duel::retreats(g),
            "HasEscapeSpecialSoul" => ["Ice01", "Ice02", "Ice03"].iter().any(|n| st.souls.iter().any(|s| s.contains(n))),
            "LevelAdvanced" => st.advanced,
            "FamKnackCutIn" => g.event_flags.contains(&format!("cut{}", s(c, "Value"))),
            "ChallengeBGMLevel" => cmp(st.bgm_level as f64, 1.0),
            "LoseSearch" => !g.win,
            "AdvanceConditionMetOnWin" => duel::advances(g),
            "ChallengeCanAdvance5" => st.coins >= 400 && st.round + 5 <= 99,
            "ChallengeCanAdvance10" => st.coins >= 800 && st.round + 10 <= 99,
            "SearchResumed" => g.resumed,
            "AfterRetry" => st.retry,
            "KnackOveruse" => st.cool >= 3,
            "CurrentTurn" => cmp(st.turn as f64, 1.0),
            "FamAlcoholPercent" => cmp(st.fam_alcohol as f64 * 100.0 / st.fam_max.max(1) as f64, 50.0) || st.fam_alcohol * 100 / st.fam_max.max(1) >= c["Value"].as_i64().unwrap_or(50) as i32,
            "FamDefeatSealedOnCheer" => duel::sealed(g),
            "RabbitHasMemo" => g.event_flags.contains("rabbit_memo"),
            "CanResumeSearch" => st.stage == "search",
            "TripDeath" => g.event_flags.contains("trip"),
            "FamRoomMorningTalk" => st.morning,
            "SoulEnduresRecall" => duel::ALL_KEYS.iter().all(|k| st.has(k)),
            "OneNightEnding" => st.one_night >= 3,
            "SeenFirstPlayHelp" => g.m.seen.iter().any(|x| x == "first"),
            _ => false,
        }
    }
    /// Runs the next command.
    fn next(&mut self, g: &mut G) -> Option<Act> {
        let c = loop { let fr = self.st.last_mut()?; if fr.i < fr.list.len() { fr.i += 1; break fr.list[fr.i - 1].clone() } self.st.pop(); };
        let dur = |d: f32| f(&c, "Duration", d);
        let fade = |g: &mut G, v: f32, d: f32| { g.black.go(v, d) };
        let hold = |d: f32| if waits(&c) { Act::Wait(d) } else { Act::Go };
        Some(match s(&c, "c") {
            // --- flow ---
            "If" => { let k = if self.test(g, &c["Conditions"]) { "ThenCommands" } else { "ElseCommands" }; self.push(&c[k]); Act::Go }
            "Switch" => { let hit = c["Cases"].as_array().into_iter().flatten().find(|k| self.test(g, &k["Conditions"])).cloned(); if let Some(k) = hit { self.push(&k["Commands"]) } Act::Go }
            "Random" => {
                let v = c["Candidates"].as_array().cloned().unwrap_or_default();
                let w: Vec<f32> = v.iter().map(|x| f(x, "Weight", 1.0)).collect();
                if let Some(k) = duel::pick(&w) { self.push(&v[k]["Commands"]) }
                Act::Go
            }
            "Label" => Act::Go,
            "Jump" => {
                let n = s(&c, "Label").to_string();
                let has = |l: &Rc<Vec<Value>>| l.iter().position(|x| x["c"] == "Label" && x["Name"] == n.as_str());
                if let Some(k) = self.st.iter().rposition(|x| has(&x.list).is_some()) { self.st.truncate(k + 1); let fr = &mut self.st[k]; fr.i = has(&fr.list).unwrap() } else { eprintln!("no label {n}") }
                Act::Go
            }
            "RunScript" => { let v = g.script(s(&c, "Script")); if v.is_null() { eprintln!("no script {}", s(&c, "Script")) } self.push(&v); Act::Go }
            "Wait" => Act::Wait(f(&c, "Seconds", 1.0)),
            "WaitScriptTime" => { if self.start < 0.0 { self.start = 0.0 } Act::Wait((f(&c, "Seconds", 0.0) as f64 - (g.t - self.start)).max(0.0) as f32) }
            "WaitMovieTime" => { let t = g.comic.film.as_ref().map(|v| v.borrow().time()).unwrap_or(0.0); Act::Wait((f(&c, "Seconds", 0.0) as f64 - t).max(0.0) as f32) }
            "WaitNext" => Act::Tap,
            // --- speech ---
            "Dialogue" | "DialogueNoVoice" | "VoiceSyncDialogue" => {
                let t = s(&c, "Text").to_string();
                let v = if s(&c, "c") == "Dialogue" { c["Voice"].as_str() } else { Some("") };
                let auto = c["Auto"] == true;
                if s(&c, "c") == "VoiceSyncDialogue" { g.say(&t, true, Some(""), f(&c, "WaitTimeAfterFinishTextAnimation", 0.0), f(&c, "TextSpeed", 1.0)); return Some(Act::Go) }
                g.say(&t, auto, v, f(&c, "WaitTimeAfterFinishTextAnimation", 0.0), f(&c, "TextSpeed", 1.0));
                if t.is_empty() || auto { Act::Go } else { Act::Talk }
            }
            "SetComicDialoguePosition" => { g.comic.pos = if c["Reset"] == true { None } else { Some(vec2(f(&c["Position"], "X", 50.0), f(&c["Position"], "Y", 50.0))) }; Act::Go }
            // --- sound ---
            "PlaySE" => {
                let n = s(&c, "Sound").to_string();
                let id = g.se_as(&n, s(&c, "Name"), c["Loop"] == true);
                if id == 0 && n.starts_with("T_") && !g.skip { let v = Video::sound_only(&n); g.se.insert(if s(&c, "Name").is_empty() { "film".into() } else { s(&c, "Name").into() }, v); }
                Act::Go
            }
            "StopSE" => { if let Some(i) = g.se.remove(s(&c, "Name")) { audio::stop(i, f(&c, "FadeOutTime", 0.0)) } Act::Go }
            "PlayBGM" => { let n = s(&c, "Sound").to_string(); let once = n.ends_with("_Once"); let n = n.trim_start_matches("SC_").trim_end_matches("_Once").to_string(); audio::bgm(&n, f(&c, "FadeInTime", 1.0), f(&c, "FadeOutTime", 1.0), !once); Act::Go }
            "StopBGM" => { audio::stop_kind(Kind::Bgm, f(&c, "FadeOutTime", 1.0)); Act::Go }
            "SetBGMVolume" => { audio::bgm_volume(f(&c, "Volume", 1.0), dur(0.5)); Act::Go }
            "SetVoiceEffect" => { g.abyss = true; Act::Go }
            "ClearVoiceEffect" => { g.abyss = false; Act::Go }
            // --- images ---
            "FadeIn" => { fade(g, 0.0, dur(1.0)); hold(dur(1.0)) }
            "FadeOut" => { fade(g, 1.0, dur(1.0)); hold(dur(1.0)) }
            "WhiteOut" => { let k = &c["Color"]; let q = |n: &str| k[n].as_f64().unwrap_or(255.0) as f32 / 255.0; g.white_col = Color::new(q("R"), q("G"), q("B"), 1.0); g.white.go(1.0, dur(0.5)); hold(dur(0.5)) }
            "HideWhiteOut" => { g.white.go(0.0, dur(0.5)); hold(dur(0.5)) }
            "SetVignette" => { g.vig.go(f(&c, "Intensity", 0.4), dur(0.5)); Act::Go }
            "ResetVignette" => { g.vig.go(0.4, dur(0.5)); Act::Go }
            "EnableDrunkEffect" => { g.drunk_on = c["Enabled"] == true; Act::Go }
            "SetDrunkEffectLevel" => { g.drunk.go(f(&c, "Level", 0.0), 0.6); Act::Go }
            "SetScreenDark" => { g.dark.go(f(&c, "DarkAdd", 0.35), dur(0.5)); Act::Go }
            "ResetScreenDark" => { g.dark.go(0.0, dur(0.5)); Act::Go }
            "RadialBlur" => { let d = dur(0.4); g.blur = (d, d); Act::Go }
            "ShowNoise" => { g.noise = 1.0; Act::Go }
            "HideNoise" => { g.noise = 0.0; Act::Go }
            "CameraShake" => { let sl = s(&c, "Rig").contains("Slow"); g.shake = (dur(0.5), if sl { 2.5 } else { 5.0 }); Act::Go }
            "SetCameraOffset" => {
                let d = dur(0.0);
                if c["OverrideLocation"] != false { let o = vec(&c["Location"]); g.off.go(o, d) }
                let r = &c["Rotation"]; g.rot.go(vec3(f(r, "Pitch", 0.0), f(r, "Yaw", 0.0), f(r, "Roll", 0.0)), d);
                Act::Go
            }
            "ResetCameraOffset" | "ReleaseWinCamera" => { g.off.go(Vec3::ZERO, dur(0.0)); g.rot.go(Vec3::ZERO, dur(0.0)); Act::Go }
            "SetCameraFOV" => { let v = f(&c, "FOV", if g.seated { 70.0 } else { g.m.fov }); g.fov.go(v, dur(0.0)); Act::Go }
            "SetPlayerLocation" => { g.pos = vec(&c["Location"]); g.seated = false; Act::Go }
            "SetPlayerRotation" => { g.yaw = f(&c["Rotation"], "Yaw", 0.0); g.pitch = f(&c["Rotation"], "Pitch", 0.0); Act::Go }
            "WarpPlayer" => { crate::search::warp(g, s(&c, "Point")); Act::Go }
            "ShowSubLevel" | "HideSubLevel" => {
                let on = s(&c, "c") == "ShowSubLevel";
                // the bar's lights exist in two sets, and a script that switches one off means both; the intro has its own, much weaker set
                if s(&c, "Level").ends_with("Light_Search") && !on { g.level("Light_Search_Backup", false) }
                if s(&c, "Level").ends_with("Light_Event000") { g.plain = on }
                let l = s(&c, "Level").to_string();
                g.level(&l, on);
                Act::Go
            }
            "SetDepthOfField" => { let n = f(&c, "Fstop", 0.8); g.focus.go(if n < 0.6 { 1.0 } else { 0.6 }, dur(0.3)); Act::Go }
            "ResetDepthOfField" => { g.focus.go(0.0, dur(0.3)); Act::Go }
            "HideFrame" | "PreloadFamAnim" | "PreloadMovie" | "PreloadClass" | "PreloadFamKnackCutIn" | "WaitCameraFade" | "SetPresentationLevel" | "PrepareBoardDrinkPreview" => Act::Go,
            // --- the hostess ---
            "PlayFamAnim" | "PlayFamAnimNoVoice" | "PlayFamAnimKeepCamera" | "PlaySearchFamAnim" => {
                let a = tag(&c["Anim"]);
                let sc = c["Script"].as_str().map(|x| x.to_string());
                let quiet = s(&c, "c") == "PlayFamAnimNoVoice" && sc.is_none();
                let a = if a.ends_with(".1frame") { a.trim_end_matches(".1frame").to_string() } else { a };
                let first = tag(&c["Anim"]).ends_with(".1frame");
                let l = g.play_fam(&a, if quiet || first { Some("-") } else { sc.as_deref() });
                if first { if let Some(v) = &g.fam { v.borrow_mut().hold = true } }
                if let Some(h) = c["PlayerAnim"].as_str() { g.hands = crate::game::Hands { anim: h.into(), from: 0.0, max: f(&c, "PlayerAnimMaxFrame", 24.0) as usize, stay: c["PlayerAnimAutoRemove"] == false, on: true, sides: 0 } }
                if c["CameraOffsetOnPlay"] == true { g.off.go(vec(&c["CameraOffset"]), 0.25) }
                if waits(&c) && l > 0.0 { Act::Wait(l) } else { Act::Go }
            }
            "ShowSearchFam" => { g.fam_in = true; Act::Go }
            "HideSearchFam" => { g.fam_in = false; Act::Go }
            "SetFamInRoom" | "SetPlayerInFamRoom" => { let b = c["bInRoom"] == true; if s(&c, "c") == "SetFamInRoom" { g.s.in_room = b; g.level("LV_Sandbox_SearchMode_Fam", !b) } else { crate::search::enter_room(g, b) } Act::Go }
            "SetFamRoomDocumentsRead" => { g.s.docs = c["bRead"] == true; Act::Go }
            "ClearFamRoomMorningTalk" => { g.s.morning = false; Act::Go }
            "RecordOneNight" => { g.s.one_night += 1; Act::Go }
            // --- hands, videos ---
            "PlayPlayerAnim" => { g.hands = crate::game::Hands { anim: s(&c, "Anim").into(), from: 0.0, max: { let m = f(&c, "MaxFrame", 0.0) as usize; if m == 0 { 35 } else { m } }, stay: c["AutoRemove"] == false, on: true, sides: 0 }; Act::Go }
            "HidePlayerAnim" => { g.hands.on = false; Act::Go }
            "PlayMovie" => { let n = g.asset(s(&c, "Movie"))["FamAnimationData"].clone(); let m = n["MediaSource"].as_str().map(|x| x.to_string()).unwrap_or(s(&c, "Movie").into()); g.comic.film = Some(Rc::new(RefCell::new(Video::open(&m, n["MediaPlayerOptions"]["Loop"] == "Enabled", !g.skip)))); self.movie_t = g.t; if c["Wait"] == true { Act::Film } else { Act::Go } }
            "StopMovie" => { g.comic.film = None; Act::Go }
            "PauseMovie" => { if let Some(v) = &g.comic.film { v.borrow_mut().pause(true) } Act::Go }
            "PlayFullscreenMovie" => { let m = s(&c, "Movie"); g.screen = Some(Rc::new(RefCell::new(Video::open(m, false, true)))); g.screen_key = c["ChromaKey"] == true; g.screen_keep = c["KeepOnEnd"] == true; if waits(&c) { Act::Film } else { Act::Go } }
            "WaitFullscreenMovie" => Act::Film,
            "HideFullscreenMovie" => { g.screen = None; Act::Go }
            "PlayFullscreenFlipbook" => { g.screen_flip = Some((s(&c, "Flipbook").into(), 0.0, f(&c, "Height", 100.0), c["Loop"] == true)); Act::Go }
            "StopFullscreenFlipbook" => { g.screen_flip = None; Act::Go }
            "ShowScreenImage" => { let mut t = Tw::new(0.0); t.go(1.0, f(&c, "FadeSeconds", 0.3)); g.screen_img = Some((s(&c, "Image").into(), vec2(f(&c["Position"], "X", 50.0), f(&c["Position"], "Y", 50.0)), f(&c, "Height", 50.0), f(&c, "Angle", 0.0), t)); Act::Go }
            "HideScreenImage" => { g.screen_img = None; Act::Go }
            // --- comic pages ---
            "StartComic" | "StartComicNoSkip" => { let k = &mut g.comic; k.on = true; k.img.clear(); k.black = Tw::new(1.0); k.off = Tw::new(Vec2::ZERO); k.zoom = Tw::new(1.0); k.skip = s(&c, "c") == "StartComic"; k.flips.clear(); k.glow.clear(); k.backdrop.clear(); k.key = false; k.pos = None; Act::Go }
            "EndComic" => { let k = &mut g.comic; k.on = false; k.film = None; k.flips.clear(); k.glow.clear(); k.overlay.clear(); g.skip = false; Act::Go }
            "ChangeComicImage" => { let k = &mut g.comic; k.img = s(&c, "Image").into(); k.full = c["FullMode"] == true || k.img.starts_with("MT_"); k.off = Tw::new(Vec2::ZERO); k.zoom = Tw::new(1.0); k.key = false; k.backdrop.clear(); k.flips.clear(); crate::gfx::preload(&k.img.clone()); if k.img.is_empty() || !k.img.starts_with("MT_") { crate::gfx::tex(&k.img); } Act::Go }
            "ShowComicChromaKey" => { let k = &mut g.comic; k.img = s(&c, "Image").into(); k.key = true; k.backdrop = s(&c, "BackdropImage").into(); k.full = true; Act::Go }
            "ShowComicImageOverlay" => { g.comic.overlay = s(&c, "Image").into(); Act::Go }
            "ShowComicFlipbook" => { g.comic.flips.push((s(&c, "Flipbook").into(), vec2(f(&c["Center"], "X", 50.0), f(&c["Center"], "Y", 50.0)), f(&c, "Height", 128.0) * 1.0, 1.0)); Act::Go }
            "MoveComicImage" => { let k = &mut g.comic; k.off.go(vec2(f(&c["Offset"], "X", 0.0), f(&c["Offset"], "Y", 0.0)), dur(0.0)); k.zoom.go(f(&c, "Scale", 1.0), dur(0.0)); Act::Go }
            "ComicBlackOut" => { g.comic.black.go(1.0, dur(0.5)); hold(dur(0.5)) }
            "HideComicBlackOut" => { g.comic.black.go(0.0, dur(0.5)); hold(dur(0.5)) }
            "ShowGlowImage" => { let t = g.t as f32; g.comic.glow.push((s(&c, "Image").into(), vec2(f(&c["Position"], "X", 50.0), f(&c["Position"], "Y", 50.0)), f(&c, "Height", 50.0), f(&c, "Angle", 0.0), t)); Act::Go }
            "HideGlowImages" => { g.comic.glow.clear(); Act::Go }
            // --- table, board, effects ---
            "ShowBoard" => { g.board.go(0.0, 0.8 / f(&c, "Speed", 1.0)); g.se("RotateBoard"); Act::Go }
            "HideBoard" => { g.board.go(1.0, 0.8 / f(&c, "Speed", 1.0)); Act::Go }
            "TiltBoard" => { g.tilt.go(if c["Reset"] == true { 0.0 } else { 1.0 }, 0.3); Act::Go }
            "BoardFaceToCamera" => { g.board_turn.go(1.0, 0.3); Act::Go }
            "BoardEndFaceToCamera" | "EndBoardDrinkPreview" => { g.board_turn.go(0.0, 0.3); Act::Go }
            "ShowBoardDrinkPreview" => { g.score[2].go(1.0, 1.0); g.score[0].go(1.0, 1.0); g.s.head_start = 1; g.count_notes(1, 1.0); Act::Go }
            "CountUpFamAlcoholMax" => { let m = g.s.fam_max as f32; g.score[1].go(m, 1.0); g.se(s(&c, "StepSound")); Act::Wait(1.0) }
            "ShowBoardPlayerAlcoholMaxPreview" => { g.se(s(&c, "StepSound")); Act::Go }
            "AddGlass" => { let id = f(&c, "DrinkID", 10.0) as usize; g.glasses.push(Glass { drink: id, x: 0.0, to: 0.0, label: String::new(), open: true, by: 0, t: 0.0, gone: 0.0, held: 0.0, id: g.glasses.len(), alcohol: None }); g.se("PutGlass"); Act::Go }
            "SetGlassLabel" => { let id = f(&c, "DrinkID", 0.0) as usize; if let Some(x) = g.glasses.iter_mut().find(|x| x.drink == id) { x.label = s(&c, "Text").into(); x.open = false } Act::Go }
            "RemoveAllGlasses" => { g.glasses.clear(); Act::Go }
            "ArrangeGlassesSymmetric" => { let n = g.glasses.len() as f32; for (i, x) in g.glasses.iter_mut().enumerate() { x.to = (i as f32 - (n - 1.0) / 2.0) * 52.0 } Act::Go }
            "BreakAllGlasses" => { for x in &mut g.glasses { x.gone = 0.01 } g.screen_flip = Some(("PF_KNACKEFFECT_HAMMER_A".into(), 0.0, 100.0, false)); g.shake = (0.4, 2.5); g.se("Knack_Hammer"); Act::Go }
            "ShowSelectGlassGuide" => { g.event_flags.insert("guide".into()); Act::Go }
            "HideSelectGlassGuide" => { g.event_flags.remove("guide"); Act::Go }
            "SpawnEffect" => { g.flies_on = true; Act::Go }
            "StopEffect" => { g.flies_on = false; Act::Go }
            "StopEffectImmediate" => { g.flies_on = false; g.flies.clear(); Act::Go }
            "SpawnActor" => {
                let cl = s(&c, "ActorClass");
                let t = if cl.contains("Aurea") { "T_KEY_I_02_AureaKey" } else if cl.contains("KeyGold") { "T_KEY_I_01_GoldKey" } else if cl.contains("KeySilver") { "T_KEY_I_00_SilverKey" } else if cl.contains("FamWave") { "FAM" } else { "" };
                if t == "FAM" { g.play_fam("DA_FamAnim_STANDBY_A_TYPEA_01", Some("-")); g.fam_in = true; }
                else if !t.is_empty() { let p = vec(&c["Location"]); g.actors.insert(s(&c, "Name").into(), (t.into(), Mat4::from_translation(p) * Mat4::from_scale(vec3(17.0, 1.0, 17.0)), 0.0, 0.0)); }
                Act::Go
            }
            "SetActorTexture" => { if let Some(a) = g.actors.get_mut(s(&c, "Name")) { a.0 = s(&c, "Texture").into() } Act::Go }
            "VanishActor" => { if let Some(a) = g.actors.get_mut(s(&c, "Name")) { a.3 = a.2.max(0.001) } g.se(s(&c, "SE")); Act::Wait(0.38) }
            "DestroyActor" => { if s(&c, "Name").contains("Fam") { g.fam_in = false } g.actors.remove(s(&c, "Name")); Act::Go }
            "SetKeyItemDisplayHidden" | "SetAureaFragmentDisplayHidden" => { if c["bHidden"] == false { g.event_flags.remove("keys_hidden"); } else { g.event_flags.insert("keys_hidden".into()); } Act::Go }
            // --- hud and notes ---
            "ShowMainGameHud" => { g.hud = false; Act::Go }
            "HideCoinUI" => { g.coin_ui = false; Act::Go }
            "ShowBlackBelt" => { g.belt = (s(&c, "Text").into(), 2.6); Act::Go }
            "ShowOverkillBonus" => { g.over_bonus = 3.0; Act::Go }
            "HideOverkillBonus" => { g.over_bonus = 0.0; Act::Go }
            "ShowInputGuide" => { g.guide = s(&c, "Text").into(); Act::Go }
            "HideInputGuide" => { g.guide.clear(); Act::Go }
            "ShowLevelRoundBanner" => { g.event_flags.insert("banner".into()); Act::Go }
            "LockInput" => { g.locked = f(&c, "Seconds", 1.0); Act::Go }
            "EnablePlayerControl" => { g.control = true; Act::Go }
            "DisablePlayerControl" => { g.control = false; Act::Go }
            "ShowEnding" => {
                let mut t = ui::Tree::new("WB_Ending");
                let full = s(&c, "Layout") == "Full";
                t.n("PictureSizeBox").show(!full); t.n("FullPictureScaleBox").show(full);
                for (n, w, h) in [("PictureImage", 812.0, 475.0), ("FullPictureImage", 1662.0, 794.0)] { let x = t.n(n); x.image(s(&c, "Image")); if let Some(tx) = crate::gfx::tex(s(&c, "Image")) { if let Some(b) = &mut x.b { b.w = tx.width(); b.h = tx.height() } } let _ = (w, h); }
                t.n("HeadingRoot").show(true); t.text("HeadingTextBlock", s(&c, "Heading")); t.text("HeadingSerifTextBlock", if full { "" } else { s(&c, "Voice") }); t.text("NameText", s(&c, "Name"));
                t.n("FullVoiceBand").show(full); t.n("FullVoiceText").show(full); t.text("FullVoiceText", s(&c, "Voice")); t.n("FullNameBand").show(full);
                let vk = s(&c, "Voice").trim_start_matches('#').to_string();
                if !g.skip { audio::play_once(&vk, Kind::Voice); }
                g.ending = Some(t); g.ending_a = Tw::new(0.0); g.ending_a.go(1.0, f(&c, "FadeSeconds", 0.5));
                Act::Go
            }
            "HideEnding" => { g.ending_a.go(0.0, f(&c, "FadeSeconds", 0.0)); if f(&c, "FadeSeconds", 0.0) <= 0.0 { g.ending = None } Act::Wait(f(&c, "FadeSeconds", 0.0) + f(&c, "KeepBackSeconds", 0.0)) }
            "AchieveEnding" => { let e = c["EndingID"].as_i64().unwrap_or(1) as i32; g.event_flags.insert(format!("end{e}")); if !g.m.endings.contains(&e) { g.m.endings.push(e); g.m.store() } Act::Go }
            "Achievement" => { let a = s(&c, "AchievementId").to_string(); if !g.m.trophies.contains(&a) { g.m.trophies.push(a); g.m.store() } Act::Go }
            "MarkTipAcquired" => { let a = s(&c, "ID").to_string(); if !g.m.tips.contains(&a) { g.m.tips.push(a); g.m.store() } Act::Go }
            "MarkPaintingSeen" => { let a = s(&c, "PaintingID").to_string(); if !g.s.paintings.contains(&a) { g.s.paintings.push(a) } Act::Go }
            // --- rules ---
            "AddCoin" => { g.coins(c["Amount"].as_i64().unwrap_or(0) as i32); g.se("GainCoins"); Act::Go }
            "AddCoinBattleWin" => { duel::win_coins(g); Act::Go }
            "ApplyBattleStartBonus" => { duel::start_bonus(g); Act::Go }
            "AdvanceChallengeRounds" => { let n = c["Count"].as_i64().unwrap_or(5) as i32; g.coins(if n >= 10 { -800 } else { -400 }); g.s.round += n; Act::Go }
            "SetChallengeBGMLevel" => { g.s.bgm_level = c["Level"].as_i64().unwrap_or(1) as i32; Act::Go }
            "ApproveLevelAdvance" => { g.s.approve = true; Act::Go }
            "UseBarDrink" => { g.s.bar_drink = true; Act::Go }
            "RetryFromSearchOnRetry" => { g.s.retry_from = "search".into(); Act::Go }
            "RetryFromPreviousSearchOnRetry" => { g.s.retry_from = "search_before".into(); Act::Go }
            "RetryFromLastBattleOnRetry" => { g.s.retry_from = "duel".into(); Act::Go }
            "StartMainGame" => { duel::scene(g); if c["EventScene"] != true { duel::leave_search(g); g.mode = Mode::Duel; g.changed = true } Act::Go }
            "RestartMainGame" => { g.s.mid = false; g.s.retry = false; duel::scene(g); g.mode = Mode::Duel; g.changed = true; Act::Go }
            "EndMainGame" => { g.hud = false; g.glasses.clear(); g.hands.on = false; Act::Go }
            "StartSearchMode" => { let win = c["Win"] != false; let ev = c["EventScene"] == true; crate::search::scene(g, win); if !ev { crate::search::begin(g, win); g.mode = Mode::Search; g.changed = true } Act::Go }
            "ResumeSearchMode" => { g.resumed = true; let w = g.s.win; crate::search::scene(g, w); g.win = w; g.mode = Mode::Search; g.changed = true; Act::Go }
            "ShowComic" => Act::Go,
            "WaitChoice" | "WaitChoiceWithHelp" | "ShowItemGet" | "ShowTutorial" | "WaitConfirm" | "ShowLevelUp" | "ShowGrowthScreen" | "ShowGrowthScreenLeftOnly" | "WaitSelectGlass" | "PlaySkillMovie" | "PlayStaffRoll" | "ShowDeathCall" | "WaitPickKeyItems" | "ShowTipsList" | "ShowRabbitMemo" | "ShowSoulResult" | "PlayFamKnackCutIn" | "WaitEvent" | "ChoiceDialogue" | "AcceptDialogue" | "PlaySequence" | "CallFunction" | "HideDeathCall" => Act::Block(c),
            x => { eprintln!("script command not handled: {x}"); Act::Go }
        })
    }
    /// Runs until the script ends.
    pub async fn run(&mut self, g: &mut G) {
        self.start = g.t;
        while let Some(a) = self.next(g) {
            match a {
                Act::Go => {}
                Act::Wait(t) => { if g.skip { for w in [&mut g.black, &mut g.white] { let b = w.b; w.go(b, 0.0) } } g.wait(t).await }
                Act::Tap => { g.frame().await; loop { if g.skip || g.input.tap && g.locked <= 0.0 && !menus::skip_hit(g) { break } g.frame().await; } }
                Act::Talk => { g.frame().await; loop {
                    if g.skip { break }
                    if g.input.tap && g.locked <= 0.0 && !menus::skip_hit(g) { if g.talk.shown < g.talk.total as f32 { g.talk.shown = g.talk.total as f32 } else { g.se("TextNext"); break } }
                    g.frame().await;
                } }
                Act::Film => { let mut t = 0.0; loop { let v = g.screen.clone().or(g.comic.film.clone()); let Some(v) = v else { break }; if v.borrow().ended || t > 40.0 || g.skip { break } drop(v); g.frame().await; t += g.dt } }
                Act::Block(c) => { let r = menus::block(g, self, &c).await; if r >= 0 { self.result = r } }
            }
            if g.quit { return }
        }
    }
    /// Advances a script that runs alongside a video; true when finished.
    pub fn side(&mut self, g: &mut G) -> bool {
        if self.start < 0.0 { self.start = g.t }
        self.wait -= g.dt;
        while self.wait <= 0.0 {
            match self.next(g) { None => return true, Some(Act::Wait(t)) => self.wait = t.max(0.001), Some(Act::Talk) => { self.talk = true } _ => {} }
        }
        false
    }
    pub fn arg(&self, k: &str) -> i64 { self.args.get(k).copied().unwrap_or(0) }
}
