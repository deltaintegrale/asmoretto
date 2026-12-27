// SPDX-License-Identifier: GPL-3.0-only
//! Save data: the current run, and the progress kept between runs.
use crate::fs;
use serde_json::{json, Value};

#[derive(Clone, Debug, Default)]
pub struct Save {
    pub on: bool, pub hard: bool, pub level: i32, pub round: i32, pub turn: i32, pub coins: i32, pub xp: i32, pub xp_was: i32, pub plevel: i32, pub lp: i32, pub alcohol: i32, pub max_bonus: i32, pub drop: i32, pub fam_alcohol: i32, pub fam_max: i32,
    pub hand: Vec<(i32, i32)>, pub drinks: Vec<i32>, pub rules: Vec<i32>, pub gauge: i32, pub souls: Vec<String>, pub keys: Vec<String>, pub ever_keys: Vec<String>, pub wins: i32, pub cool: i32, pub bar_drink: bool, pub ranks: Vec<(i32, i32)>,
    pub next: Vec<String>, pub now: Vec<String>, pub stage: String, pub advanced: bool, pub retry: bool, pub approve: bool, pub escape_seen: i32, pub fam_room: bool, pub in_room: bool, pub docs: bool, pub morning: bool, pub paintings: Vec<String>, pub one_night: i32, pub bgm_level: i32, pub drunk_total: i32, pub retry_from: String, pub win: bool, pub head_start: i32, pub found: Vec<String>, pub spit: bool, pub mid: bool, pub kiss: bool,
    /// Souls collected during the current or last exploration.
    pub got: Vec<String>,
}
fn iv(v: &Value) -> i32 { v.as_i64().unwrap_or(0) as i32 }
fn list(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(|s| s.to_string())).collect() }
fn ints(v: &Value) -> Vec<i32> { v.as_array().into_iter().flatten().map(iv).collect() }
fn pairs(v: &Value) -> Vec<(i32, i32)> { v.as_array().into_iter().flatten().map(|x| (iv(&x[0]), iv(&x[1]))).collect() }

impl Save {
    pub fn fresh(hard: bool, challenge: bool) -> Save { Save { on: true, hard, level: if challenge { 5 } else { 1 }, round: 1, turn: 1, coins: if challenge { 300 } else { 100 }, plevel: 1, drinks: vec![10, 20], bgm_level: 1, stage: "duel".into(), ..Default::default() } }
    pub fn json(&self) -> Value {
        let s = self;
        let mut v = json!({"hard":s.hard,"level":s.level,"round":s.round,"coins":s.coins,"xp":s.xp,"plevel":s.plevel,"lp":s.lp,"alcohol":s.alcohol,"max_bonus":s.max_bonus,"drop":s.drop,"drinks":s.drinks,"souls":s.souls,"keys":s.keys,"ever_keys":s.ever_keys,"wins":s.wins,"cool":s.cool,"bar_drink":s.bar_drink,"ranks":s.ranks,"next":s.next,"now":s.now,"stage":s.stage,"advanced":s.advanced,"approve":s.approve,"escape":s.escape_seen,"fam_room":s.fam_room,"in_room":s.in_room,"docs":s.docs,"morning":s.morning,"paintings":s.paintings,"one_night":s.one_night,"bgm_level":s.bgm_level,"win":s.win,"head_start":s.head_start,"found":s.found,"total":s.drunk_total,"fam_alcohol":s.fam_alcohol,"fam_max":s.fam_max,"spit":s.spit});
        for (k, x) in [("mid", json!(s.mid)), ("kiss", json!(s.kiss)), ("turn", json!(s.turn)), ("hand", json!(s.hand)), ("rules", json!(s.rules)), ("gauge", json!(s.gauge)), ("got", json!(s.got))] { v[k] = x }
        v
    }
    pub fn from(v: &Value) -> Save {
        if !v.is_object() { return Save::default() }
        let b = |k: &str| v[k] == true;
        Save { on: true, hard: b("hard"), level: iv(&v["level"]).clamp(1, 5), round: iv(&v["round"]).max(1), turn: if b("mid") { iv(&v["turn"]).max(1) } else { 1 }, coins: iv(&v["coins"]), xp: iv(&v["xp"]), xp_was: iv(&v["xp"]), plevel: iv(&v["plevel"]).clamp(1, 20), lp: iv(&v["lp"]), alcohol: iv(&v["alcohol"]), max_bonus: iv(&v["max_bonus"]), drop: iv(&v["drop"]), fam_alcohol: iv(&v["fam_alcohol"]), fam_max: iv(&v["fam_max"]), hand: if b("mid") { pairs(&v["hand"]) } else { vec![] }, drinks: ints(&v["drinks"]), rules: if b("mid") { ints(&v["rules"]) } else { vec![] }, gauge: if b("mid") { iv(&v["gauge"]) } else { 0 }, souls: list(&v["souls"]), keys: list(&v["keys"]), ever_keys: list(&v["ever_keys"]), wins: iv(&v["wins"]), cool: iv(&v["cool"]), bar_drink: b("bar_drink"), ranks: pairs(&v["ranks"]), got: if v["got"].is_array() { list(&v["got"]) } else { [list(&v["next"]), list(&v["now"])].concat() }, next: list(&v["next"]), now: list(&v["now"]), stage: v["stage"].as_str().unwrap_or("duel").into(), advanced: b("advanced"), retry: false, approve: b("approve"), escape_seen: iv(&v["escape"]), fam_room: b("fam_room"), in_room: b("in_room"), docs: b("docs"), morning: b("morning"), paintings: list(&v["paintings"]), one_night: iv(&v["one_night"]), bgm_level: iv(&v["bgm_level"]).max(1), drunk_total: iv(&v["total"]), retry_from: String::new(), win: b("win"), head_start: iv(&v["head_start"]), found: list(&v["found"]), spit: b("spit"), mid: b("mid"), kiss: b("kiss") }
    }
    pub fn load() -> Save { Save::from(&fs::load_save("run.json")) }
    pub fn store(&self) { fs::write_save("run.json", &self.json()) }
    /// Stores a named copy to return to ("duel", "search", "search_before").
    pub fn mark(&self, name: &str) { if name == "search" { let o = fs::load_save("mark_search.json"); if o.is_object() { fs::write_save("mark_search_before.json", &o) } } fs::write_save(&format!("mark_{name}.json"), &self.json()) }
    pub fn recall(name: &str) -> Option<Save> { let v = fs::load_save(&format!("mark_{name}.json")); v.is_object().then(|| Save::from(&v)) }
    /// The state a run continues from: during a match, the end of the exploration before it.
    pub fn resume(self) -> Save {
        if self.stage != "duel" { return self }
        let fits = |k: &Save| k.stage == "search" && k.hard == self.hard && (k.level == self.level && k.round == self.round || k.level + 1 == self.level && self.round == 1);
        let old = || Save::recall("search").filter(|_| self.round > 1);
        let Some(mut k) = Save::recall("before").filter(fits).or_else(|| old().filter(fits)) else { return self };
        k.plevel = self.plevel; k.xp = self.xp; k.xp_was = self.xp; k.lp = self.lp;
        k
    }
    /// Removes the named copies of an earlier run.
    pub fn forget() { for n in ["search", "search_before", "duel", "before"] { fs::write_save(&format!("mark_{n}.json"), &Value::Null) } }
    pub fn has(&self, k: &str) -> bool { self.keys.iter().any(|x| x == k) }
    pub fn rank(&self, id: i32) -> i32 { self.ranks.iter().find(|r| r.0 == id).map(|r| r.1).unwrap_or(0) }
    pub fn rank_up(&mut self, id: i32) { match self.ranks.iter_mut().find(|r| r.0 == id) { Some(r) => r.1 = (r.1 + 1).min(3), None => self.ranks.push((id, 1)) } }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Meta { pub lang: String, pub lang_set: bool, pub vol: [f32; 4], pub text_speed: f32, pub look: f32, pub invert: bool, pub walk: f32, pub fov: f32, pub endings: Vec<i32>, pub tips: Vec<String>, pub seen: Vec<String>, pub trophies: Vec<String>, pub effects: bool,
    /// Touch controls: direction pad instead of the joystick, back button, E button.
    pub cross: bool, pub btn_back: bool, pub btn_act: bool,
    /// Graphics: quality 0-2, render height (0 = automatic), frames per second (0 = display rate), full screen instead of 16:9, level colours, shadows, reflections, FPS counter.
    pub quality: i32, pub lines: i32, pub rate: i32, pub wide: bool, pub filter: bool, pub shadows: bool, pub mirror: bool, pub fps: bool }
impl Meta {
    /// Default settings: medium quality and 60 fps on a phone, everything on a computer.
    pub const QUALITY: i64 = if cfg!(target_os = "android") { 1 } else { 2 };
    /// Full screen, or 16:9 with black bars.
    pub const WIDE: bool = cfg!(target_os = "android");
    pub const RATE: i64 = if cfg!(target_os = "android") { 60 } else { 0 };
    pub fn load() -> Meta {
        let v = fs::load_save("settings.json");
        let f = |k: &str, d: f64| v[k].as_f64().unwrap_or(d) as f32;
        Meta { lang: v["lang"].as_str().unwrap_or("en").into(), lang_set: v["lang"].is_string(), vol: std::array::from_fn(|i| v["vol"][i].as_f64().unwrap_or(1.0) as f32), text_speed: f("text_speed", 1.0), look: f("look", 1.0), invert: v["invert"] == true, walk: f("walk", 1.0), fov: f("fov", 80.0), endings: ints(&v["endings"]), tips: list(&v["tips"]), seen: list(&v["seen"]), trophies: list(&v["trophies"]), effects: v["effects"] != false,
            cross: v["cross"] == true, btn_back: v["btn_back"] == true, btn_act: v["btn_act"] == true, quality: v["quality"].as_i64().unwrap_or(Self::QUALITY).clamp(0, 2) as i32, lines: iv(&v["lines"]), rate: v["rate"].as_i64().unwrap_or(Self::RATE) as i32, wide: v["wide"].as_bool().unwrap_or(Self::WIDE), filter: v["filter"] != false, shadows: v["shadows"] != false, mirror: v["mirror"] != false, fps: v["fps"] != false }
    }
    pub fn store(&self) { let mut v = json!({"lang":self.lang,"vol":self.vol,"text_speed":self.text_speed,"look":self.look,"invert":self.invert,"walk":self.walk,"fov":self.fov,"endings":self.endings,"tips":self.tips,"seen":self.seen,"trophies":self.trophies,"effects":self.effects});
        for (k, x) in [("cross", json!(self.cross)), ("btn_back", json!(self.btn_back)), ("btn_act", json!(self.btn_act)), ("quality", json!(self.quality)), ("lines", json!(self.lines)), ("rate", json!(self.rate)), ("wide", json!(self.wide)), ("filter", json!(self.filter)), ("shadows", json!(self.shadows)), ("mirror", json!(self.mirror)), ("fps", json!(self.fps))] { v[k] = x }
        fs::write_save("settings.json", &v)
    }
    pub fn see(&mut self, k: &str) -> bool { if self.seen.iter().any(|s| s == k) { return false } self.seen.push(k.into()); self.store(); true }
}
