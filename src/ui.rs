// SPDX-License-Identifier: GPL-3.0-only
//! Draws the game's screen layouts and reports the touched buttons.
use crate::gfx::{self, Face};
use crate::video::Video;
use macroquad::prelude::*;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Default, Debug)]
pub struct Brush { pub img: String, pub mat: String, pub w: f32, pub h: f32, pub none: bool, pub nine: Option<[f32; 4]>, pub tint: Option<[f32; 4]>, pub round: Option<(f32, f32, [f32; 4])> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Vis { Show, Hidden, Gone }
#[derive(Clone, Default)]
pub struct Slot { pub c: Option<[f32; 4]>, pub an: [f32; 4], pub al: [f32; 2], pub auto: bool, pub z: i32, pub pad: [f32; 4], pub ha: char, pub va: char, pub fill: f32, pub row: usize, pub col: usize }
#[derive(Clone)]
pub struct Node {
    pub n: String, pub t: String, pub s: Slot, pub b: Option<Brush>, pub bh: Option<Brush>, pub bp: Option<Brush>, pub x: String, pub face: Face, pub fs: f32, pub ol: Option<(f32, [f32; 4])>, pub shadow: Option<[f32; 4]>, pub ls: f32,
    pub col: Option<[f32; 4]>, pub v: Vis, pub hit: bool, pub rt: [f32; 7], pub pv: [f32; 2], pub p: Value, pub ch: Vec<Node>, pub op: f32, pub idx: usize, pub just: char,
    pub tex: Option<Texture2D>, pub film: Option<Rc<RefCell<Video>>>, pub key: bool, pub src: Option<Rect>, pub part: [f32; 4], pub off: bool, pub hover_col: Option<[f32; 4]>, pub scroll: f32,
    ds: Vec2, lines: Vec<String>, k: f32, pub rect: Rect, wrap_w: f32,
    /// Fill level of a progress bar, and the part's position on screen.
    pub k_fill: f32, pub seen: Rect,
}
#[derive(Clone, Copy, Default)]
pub struct Pointer { pub pos: Vec2, pub down: bool, pub pressed: bool, pub released: bool, pub start: Vec2, pub hover: bool }
pub struct Tree { pub root: Node, pub over: Vec<String>, pub hot: String, pub click: Vec<String>, pub alpha: f32, dummy: Node, pub m: Mat4, /// the last touched button keeps its pressed look for a moment
    lit: (String, f64) }

fn f(v: &Value) -> f32 { v.as_f64().unwrap_or(0.0) as f32 }
fn arr<const N: usize>(v: &Value) -> Option<[f32; N]> { let a = v.as_array()?; if a.len() < N { return None } let mut o = [0.0; N]; for i in 0..N { o[i] = f(&a[i]) } Some(o) }
pub fn color(v: &Value) -> Option<[f32; 4]> { let v = if v["SpecifiedColor"].is_object() { &v["SpecifiedColor"] } else { v }; v.get("R").map(|_| [f(&v["R"]), f(&v["G"]), f(&v["B"]), f(&v["A"])]) }
fn brush(v: &Value) -> Option<Brush> {
    if !v.is_object() { return None }
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Some(Brush { img: s("img"), mat: s("mat"), w: f(&v["w"]), h: f(&v["h"]), none: s("as") == "NoDrawType", nine: if s("as") == "Box" { arr(&v["m"]) } else { None }, tint: arr(&v["tint"]), round: v.get("round").map(|r| (f(&r["r"]), f(&r["w"]), arr(&r["c"]).unwrap_or([0.0; 4]))) })
}
thread_local! {
    /// All active buttons of the current frame, for the automatic player.
    pub static BUTTONS: RefCell<Vec<(String, Rect)>> = const { RefCell::new(vec![]) };
    /// Regions of larger textures that some windows use as images.
    static SPRITES: RefCell<HashMap<String, (String, [f32; 4])>> = RefCell::new(HashMap::new());
    static DEFS: RefCell<Option<Value>> = const { RefCell::new(None) };
    static TXT: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}
pub fn set_language(l: &str) {
    let v = crate::fs::json(&format!("text/{l}.json"));
    TXT.with(|t| *t.borrow_mut() = v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").replace("\r\n", "\n"))).chain(crate::words::all(l)).collect()).unwrap_or_default());
    gfx::set_text_language(l);
}
pub fn set_sprites(v: &Value) { SPRITES.with(|s| *s.borrow_mut() = v.as_object().into_iter().flatten().filter_map(|(k, a)| Some((k.clone(), (a[0].as_str()?.to_string(), [f(&a[5]), f(&a[6]), f(&a[7]), f(&a[8])])))).collect()) }
/// Localized text of the game; a leading # marks a key.
pub fn tr(k: &str) -> String { match k.strip_prefix('#') { Some(k) => TXT.with(|t| t.borrow().get(k).cloned().unwrap_or_default()), None => k.to_string() } }
pub fn trf(k: &str, a: &str) -> String { tr(k).replace("{0}", a) }
pub fn has_text(k: &str) -> bool { TXT.with(|t| t.borrow().contains_key(k.trim_start_matches('#'))) }
fn def(name: &str) -> Value { DEFS.with(|d| { let mut d = d.borrow_mut(); d.get_or_insert_with(|| crate::fs::json("ui.json"))[name].clone() }) }

impl Node {
    fn parse(v: &Value) -> Node {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let q = &v["s"];
        let c = |k: &str| q[k].as_str().and_then(|s| s.chars().next()).unwrap_or('F');
        let vis = s("v");
        let t = s("t");
        let p = v["p"].clone();
        let mut n = Node {
            n: s("n"), s: Slot { c: arr(&q["c"]), an: arr(&q["an"]).unwrap_or([0.0; 4]), al: arr(&q["al"]).unwrap_or([0.0; 2]), auto: q["auto"].as_i64() == Some(1), z: q["z"].as_i64().unwrap_or(0) as i32, pad: arr(&q["pad"]).unwrap_or([0.0; 4]), ha: c("ha"), va: c("va"), fill: f(&q["fill"]), row: q["Row"].as_u64().unwrap_or(0) as usize, col: q["Column"].as_u64().unwrap_or(0) as usize },
            b: brush(&v["b"]), bh: brush(&v["bh"]), bp: brush(&v["bp"]), x: s("x"), face: Face::of(v["f"].as_str().unwrap_or("")), fs: v["fs"].as_f64().unwrap_or(24.0) as f32, ol: v["ol"].as_array().map(|a| (f(&a[0]), arr(&a[1]).unwrap_or([0.0, 0.0, 0.0, 1.0]))), shadow: color(&p["ShadowColorAndOpacity"]).filter(|c| c[3] > 0.0), ls: f(&v["ls"]),
            col: arr(&v["col"]).or(arr(&v["bc"])), v: match vis.as_str() { "Collapsed" => Vis::Gone, "Hidden" => Vis::Hidden, _ => Vis::Show }, hit: !vis.contains("HitTestInvisible") || vis.starts_with("Self"), rt: arr(&v["rt"]).unwrap_or([0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0]), pv: arr(&v["pv"]).unwrap_or([0.5, 0.5]),
            op: p["RenderOpacity"].as_f64().unwrap_or(1.0) as f32, idx: p["ActiveWidgetIndex"].as_u64().unwrap_or(0) as usize, just: p["Justification"].as_str().and_then(|s| s.chars().next()).unwrap_or('L'),
            tex: None, film: None, key: false, src: None, part: [0.0, 0.0, 1.0, 1.0], off: false, hover_col: None, scroll: 0.0, ds: Vec2::ZERO, lines: vec![], k: 1.0, rect: Rect::new(0.0, 0.0, 0.0, 0.0), wrap_w: 0.0, k_fill: 0.0, seen: Rect::new(0.0, 0.0, 0.0, 0.0),
            ch: v["ch"].as_array().map(|a| a.iter().map(Node::parse).collect()).unwrap_or_default(), p, t,
        };
        if n.t == "Border" { let q = &n.p["Padding"]; if q.is_object() { let z = [f(&q["Left"]), f(&q["Top"]), f(&q["Right"]), f(&q["Bottom"])]; for c in &mut n.ch { c.s.pad = z } } }
        // without a stored value, the engine's default applies
        let start = match n.t.as_str() { "Overlay" => Some(('L', 'T')), "Button" | "UINavButtonBase" => Some(('C', 'C')), _ => None };
        if let Some((h, w)) = start { for (i, c) in n.ch.iter_mut().enumerate() { if c.n == "Frame" { continue } let q = &v["ch"][i]["s"]; if q["ha"].is_null() { c.s.ha = h } if q["va"].is_null() { c.s.va = w } } }
        if n.t.starts_with("WB_") {
            let d = def(&n.t);
            if d.is_object() {
                let mut r = Node::parse(&d);
                let g = |k: &str| if n.p.get(k).is_some() { n.p[k].clone() } else { d["cdo"][k].clone() };
                if n.t.starts_with("WB_UINavButton") || n.t.contains("ChoiceButton") || n.t == "WB_Setting_OptionRow" || n.t == "WB_TutorialDialogButton" || n.t == "WB_ChoiseSimpleButton" {
                    if r.t == "SizeBox" { for (k, o) in [("WidthOverride", "In Width Override"), ("HeightOverride", "In Height Override")] { let x = g(o); if !x.is_null() { r.p[k] = x } } }
                    let (c, h) = (color(&g("TextDefaultColor")), color(&g("TextNavigatedColor")));
                    let txt = g("ComponentText").as_str().unwrap_or("").to_string();
                    let (fo, size) = (g("FontOverride")["FontObject"].as_str().map(Face::of), g("FontSize").as_f64());
                    if let Some(t) = r.find_mut("NavText") { if !txt.is_empty() || n.t.contains("UINav") { t.x = txt } if g("bUseTextColor") == true { t.col = c; t.hover_col = h } if let Some(z) = fo { t.face = z } if let Some(z) = size { t.fs = z as f32 } }
                    if let Some(b) = r.find_mut("NavButton") { for (k, w) in [("sb", 0), ("sbh", 1), ("sbp", 2)] { if let Some(x) = brush(&v[k]).or_else(|| brush(&d[k]).filter(|_| n.t == "WB_UINavButton_Text" || n.t == "WB_ChoiseSimpleButton")) { match w { 0 => b.b = Some(x), 1 => b.bh = Some(x), _ => b.bp = Some(x) } } } }
                }
                if n.t == "WB_CommonButton" { let x = g("In Text").as_str().unwrap_or("").to_string(); if let Some(t) = r.find_mut("TextBlock") { t.x = x } }
                if n.t == "WB_Common_Frame" { let x = g("HeadingText").as_str().unwrap_or("").to_string(); if !x.is_empty() { if let Some(t) = r.find_mut("HeadingRoot") { t.v = Vis::Show } if let Some(t) = r.find_mut("HeadingTextBlock") { t.x = x } } let x = g("HeadingSerifText").as_str().unwrap_or("").to_string(); if let Some(t) = r.find_mut("HeadingSerifTextBlock") { t.x = x } }
                if n.t == "WB_GameOver_Gauge" { if let Some(t) = r.find_mut("TextBlock_55") { t.face = Face::Main; t.fs = 28.0 } if let Some(t) = r.find_mut("Overlay_Icon") { t.op = 0.0 } }
                if n.t == "WB_Setting_OptionRow" { if let Some(h) = r.find_mut("HBox") { h.s.pad = [20.0, 0.0, 18.0, 0.0] } }
                if n.t == "WB_Setting_VolumeRow" { let x = g("LabelText").as_str().unwrap_or("").to_string(); if let Some(t) = r.first_text() { t.x = x } }
                n.ch = vec![r];
            }
        }
        n
    }
    pub fn find(&self, name: &str) -> Option<&Node> { if self.n == name { return Some(self) } self.ch.iter().find_map(|c| c.find(name)) }
    pub fn find_mut(&mut self, name: &str) -> Option<&mut Node> { if self.n == name { return Some(self) } self.ch.iter_mut().find_map(|c| c.find_mut(name)) }
    pub fn first_text(&mut self) -> Option<&mut Node> { if self.t.ends_with("TextBlock") { return Some(self) } self.ch.iter_mut().find_map(|c| c.first_text()) }
    pub fn at(&mut self, path: &str) -> Option<&mut Node> { let mut n = self; for s in path.split('/') { n = n.find_mut(s)? } Some(n) }
    pub fn show(&mut self, b: bool) { self.v = if b { Vis::Show } else { Vis::Gone } }
    pub fn image(&mut self, name: &str) { self.b.get_or_insert_with(Brush::default).img = name.into(); if let Some(b) = &mut self.b { b.none = false } }
    pub fn each(&mut self, g: &mut dyn FnMut(&mut Node)) { g(self); for c in &mut self.ch { c.each(g) } }
    pub fn size(&self) -> Vec2 { self.ds }

    fn measure(&mut self) -> Vec2 {
        if self.v == Vis::Gone { self.ds = Vec2::ZERO; return self.ds }
        let wrapw = self.wrap_w;
        for c in &mut self.ch { if wrapw > 0.0 && c.wrap_w == 0.0 { c.wrap_w = wrapw - c.s.pad[0] - c.s.pad[2] } }
        if self.t == "CanvasPanel" { for c in &mut self.ch { if let Some(q) = c.s.c { if !c.s.auto && c.s.an[0] == c.s.an[2] { c.wrap_w = q[2] } } } }
        if self.t == "SizeBox" { let w = f(&self.p["WidthOverride"]); if w > 0.0 && self.p["bOverride_WidthOverride"] != false { for c in &mut self.ch { c.wrap_w = w - c.s.pad[0] - c.s.pad[2] } } }
        if self.t == "WidgetSwitcher" { let i = self.idx.min(self.ch.len().max(1) - 1); if let Some(c) = self.ch.get_mut(i) { let q = c.measure(); self.ds = q + pad(&c.s) } else { self.ds = Vec2::ZERO } return self.ds }
        for c in &mut self.ch { c.measure(); }
        let vis: Vec<&Node> = self.ch.iter().filter(|c| c.v != Vis::Gone).collect();
        let max = vis.iter().fold(Vec2::ZERO, |a, c| a.max(c.ds + pad(&c.s)));
        self.ds = match self.t.as_str() {
            "TextBlock" | "BCS_FitTextBlock" | "RichTextBlock" => {
                let s = tr(&self.x);
                let px = self.fs * 4.0 / 3.0;
                let at = f(&self.p["WrapTextAt"]);
                let w = if at > 0.0 { at } else if self.p["AutoWrapText"] == true { self.wrap_w } else { 0.0 };
                self.lines = gfx::wrap(&s, self.face, px, w);
                let lw = self.lines.iter().map(|l| gfx::width(l, self.face, px) + self.ls * px / 1000.0 * l.chars().count() as f32).fold(0.0, f32::max);
                let lh = gfx::metrics(self.face, px).0 * self.p["LineHeightPercentage"].as_f64().unwrap_or(1.0) as f32;
                vec2(lw, lh * self.lines.len() as f32)
            }
            "Image" => self.b.as_ref().map(|b| vec2(b.w, b.h)).unwrap_or(vec2(32.0, 32.0)),
            // an empty button takes the size of its invisible image
            "Button" if self.ch.is_empty() => self.b.as_ref().map(|b| vec2(b.w, b.h)).unwrap_or(max),
            "Spacer" => vec2(f(&self.p["Size"]["X"]), f(&self.p["Size"]["Y"])),
            "SizeBox" => {
                let g = |k: &str| self.p.get(k).filter(|_| self.p[format!("bOverride_{k}")] != false).map(f);
                let mut r = max;
                if let Some(v) = g("MinDesiredWidth") { r.x = r.x.max(v) }
                if let Some(v) = g("MinDesiredHeight") { r.y = r.y.max(v) }
                if let Some(v) = g("MaxDesiredWidth") { r.x = r.x.min(v) }
                if let Some(v) = g("MaxDesiredHeight") { r.y = r.y.min(v) }
                if let Some(v) = g("WidthOverride") { r.x = v }
                if let Some(v) = g("HeightOverride") { r.y = v }
                r
            }
            "VerticalBox" | "ScrollBox" => vis.iter().fold(Vec2::ZERO, |a, c| { let q = c.ds + pad(&c.s); vec2(a.x.max(q.x), a.y + q.y) }),
            "HorizontalBox" => vis.iter().fold(Vec2::ZERO, |a, c| { let q = c.ds + pad(&c.s); vec2(a.x + q.x, a.y.max(q.y)) }),
            "UniformGridPanel" => { let (r, c) = vis.iter().fold((0, 0), |a, c| (a.0.max(c.s.row + 1), a.1.max(c.s.col + 1))); let g = self.grid_pad(); vec2((max.x + g.x) * c as f32, (max.y + g.y) * r as f32) }
            "CanvasPanel" => vis.iter().fold(Vec2::ZERO, |a, c| { let q = c.s.c.unwrap_or([0.0; 4]); let sz = if c.s.auto { c.ds } else { vec2(q[2], q[3]) }; let e = vec2(if c.s.an[0] == c.s.an[2] { (q[0] - sz.x * c.s.al[0]).max(0.0) + sz.x } else { 0.0 }, if c.s.an[1] == c.s.an[3] { (q[1] - sz.y * c.s.al[1]).max(0.0) + sz.y } else { 0.0 }); a.max(e) }),
            "Slider" if self.p["Orientation"] == "Orient_Vertical" => vec2(28.0, 100.0),
            "ProgressBar" | "Slider" => vec2(100.0, 20.0),
            _ => max,
        };
        self.ds
    }
    fn grid_pad(&self) -> Vec2 { let p = &self.p["SlotPadding"]; vec2(f(&p["Left"]) + f(&p["Right"]), f(&p["Top"]) + f(&p["Bottom"])) }
}
fn pad(s: &Slot) -> Vec2 { vec2(s.pad[0] + s.pad[2], s.pad[1] + s.pad[3]) }
/// Places a child of desired size `d` in an area, following its alignment.
fn place(s: &Slot, d: Vec2, a: Rect) -> Rect {
    let a = Rect::new(a.x + s.pad[0], a.y + s.pad[1], a.w - s.pad[0] - s.pad[2], a.h - s.pad[1] - s.pad[3]);
    let g = |k: char, o: f32, l: f32, d: f32| match k { 'F' => (o, l), 'C' => (o + (l - d) / 2.0, d), 'R' | 'B' => (o + l - d, d), _ => (o, d) };
    let (x, w) = g(s.ha, a.x, a.w, d.x);
    let (y, h) = g(s.va, a.y, a.h, d.y);
    Rect::new(x, y, w, h)
}

struct Ctx<'a> { p: Pointer, over: &'a mut Vec<String>, hits: Vec<(String, bool)>, path: Vec<String>, hot: String, lit: String }
impl Ctx<'_> {
    fn inside(&self, m: &Mat4, r: Rect, p: Vec2) -> bool { let q = m.inverse().transform_point3(vec3(p.x, p.y, 0.0)); q.x >= r.x && q.y >= r.y && q.x < r.x + r.w && q.y < r.y + r.h }
}

impl Node {
    fn draw(&mut self, r: Rect, m: Mat4, a: f32, tint: [f32; 4], hot: u8, cx: &mut Ctx) {
        self.rect = r;
        if self.v != Vis::Show { return }
        let a = a * self.op * if self.off && self.hit { 0.45 } else { 1.0 };
        let mut m = m;
        let q = self.rt;
        if q != [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0] {
            let c = vec3(r.x + r.w * self.pv[0], r.y + r.h * self.pv[1], 0.0);
            m = m * Mat4::from_translation(c + vec3(q[0], q[1], 0.0)) * Mat4::from_rotation_z(q[4].to_radians()) * Mat4::from_scale(vec3(q[2], q[3], 1.0)) * Mat4::from_translation(-c);
        }
        let (p0, p1) = (m.transform_point3(vec3(r.x, r.y, 0.0)), m.transform_point3(vec3(r.x + r.w, r.y + r.h, 0.0)));
        self.seen = Rect::new(p0.x, p0.y, p1.x - p0.x, p1.y - p0.y);
        cx.path.push(self.n.clone());
        let button = matches!(self.t.as_str(), "Button" | "UINavButtonBase");
        let mut hot = hot;
        if button {
            hot = 0;
            let me = cx.path.join("/");
            if !self.off && a > 0.02 { BUTTONS.with(|b| b.borrow_mut().push((me.clone(), self.seen))); cx.hits.push((me.clone(), cx.inside(&m, r, cx.p.pos))); if me == cx.lit { hot = 2 } else if cx.over.contains(&me) { hot = if cx.p.down { 2 } else { 1 } } }
            if self.off { cx.hits.retain(|h| h.0 != me) }
        }
        if hot > 0 && self.t.starts_with("WB_") { cx.hot = self.n.clone() }
        unsafe { get_internal_gl().quad_gl.push_model_matrix(m) }
        let s0 = gfx::scale();
        let dim = 1.0;
        let mul = |c: [f32; 4]| { let mut k = gfx::srgb([c[0] * tint[0], c[1] * tint[1], c[2] * tint[2], c[3] * tint[3]]); k.a *= a * dim; k };
        let white = [1.0; 4];
        match self.t.as_str() {
            "Image" | "Border" | "Button" | "UINavButtonBase" => {
                let has = |b: &&Brush| !b.img.is_empty() || b.tint.is_some() || b.round.is_some();
                let b = match hot { 2 => self.bp.as_ref().filter(has).or(self.bh.as_ref().filter(has)).or(self.b.as_ref()), 1 => self.bh.as_ref().filter(has).or(self.b.as_ref()), _ => self.b.as_ref() };
                let c = self.col.unwrap_or(white);
                let t = b.and_then(|b| b.tint).unwrap_or(white);
                let c = mul([c[0] * t[0], c[1] * t[1], c[2] * t[2], c[3] * t[3]]);
                if a > 0.003 && r.w > 0.0 && r.h > 0.0 {
                    if let Some(v) = &self.film {
                        // a full-page background video covers the whole width of a wide screen
                        let (v, whole) = (v.borrow(), crate::game::design());
                        let z = if !self.key && whole.w > 1921.0 && r.w >= 1920.0 && r.w < whole.w && r.h >= 1079.0 { gfx::cover(v.w as f32, v.h as f32, whole) } else { r };
                        gfx::film(&v, z, self.key, c)
                    }
                    else if let Some(t) = &self.tex { { let q = self.part; let z = Rect::new(r.x + r.w * q[0], r.y + r.h * q[1], r.w * q[2], r.h * q[3]); match self.src { Some(s) => gfx::img_part(t, z, s, c), None => gfx::img(t, z, c) } } }
                    else if let Some(b) = b {
                        if b.none || !b.mat.is_empty() && b.img.is_empty() {}
                        else if let Some((q, w, oc)) = b.round { if w > 0.0 { gfx::round_rect(r, q, mul(oc)); gfx::round_rect(Rect::new(r.x + w, r.y + w, r.w - 2.0 * w, r.h - 2.0 * w), q - w, c) } else { gfx::round_rect(r, q, c) } }
                        else if b.img.is_empty() { if !button || b.tint.is_some() { draw_rectangle(r.x, r.y, r.w, r.h, c) } }
                        else if b.img == "T_MainGame_RunSkillFrame" && r.h >= 1079.0 && crate::game::design().w > 1921.0 { if let Some(t) = gfx::tex(&b.img) { gfx::wide_frame(&t, crate::game::design(), c) } }
                        else if let Some((t, s)) = SPRITES.with(|s| s.borrow().get(&b.img).cloned()).and_then(|(t, uv)| gfx::tex(&t).map(|t| { let (w, h) = (t.width(), t.height()); (t, Rect::new(uv[0] * w, uv[1] * h, (uv[2] - uv[0]) * w, (uv[3] - uv[1]) * h)) })) { gfx::img_part(&t, r, s, c) }
                        else if let Some(t) = gfx::tex(&b.img) { match (b.nine, self.src) { (Some(n), _) => gfx::nine(&t, r, n, c), (_, Some(s)) => gfx::img_part(&t, r, s, c), _ => gfx::img(&t, r, c) } }
                    } else if !button { draw_rectangle(r.x, r.y, r.w, r.h, c) }
                }
            }
            "BackgroundBlur" => { if a > 0.0 { draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.35 * a)) } }
            "TextBlock" | "BCS_FitTextBlock" | "RichTextBlock" => {
                let mut px = self.fs * 4.0 / 3.0;
                if self.t == "BCS_FitTextBlock" && self.ds.x > r.w && r.w > 1.0 { px *= (r.w / self.ds.x).max(self.p["MinScale"].as_f64().unwrap_or(0.5) as f32) }
                let sc = (m.x_axis.truncate().length()).max(0.01);
                gfx::set_scale(s0 * sc);
                let lh = gfx::metrics(self.face, px).0;
                let lp = self.p["LineHeightPercentage"].as_f64().unwrap_or(1.0) as f32;
                let c = mul(if hot > 0 { self.hover_col.or(self.col).unwrap_or(white) } else { self.col.unwrap_or(white) });
                let mut y = r.y + if self.t == "BCS_FitTextBlock" { (r.h - lh * lp * self.lines.len() as f32) / 2.0 } else { 0.0 };
                for l in &self.lines {
                    let w = gfx::width(l, self.face, px);
                    let x = match self.just { 'C' => r.x + (r.w - w) / 2.0, 'R' => r.x + r.w - w, _ => r.x };
                    if let Some(s) = self.shadow { gfx::text(l, x + 1.0, y + 1.0, self.face, px, mul(s), None) }
                    gfx::text(l, x, y, self.face, px, c, self.ol.map(|o| (o.0, mul(o.1))));
                    y += lh * lp;
                }
                gfx::set_scale(s0);
            }
            _ => {}
        }
        unsafe { get_internal_gl().quad_gl.pop_model_matrix() }
        let mut t2 = tint;
        if self.t.starts_with("WB_") { if let Some(c) = self.col { for i in 0..4 { t2[i] *= c[i] } } }
        let kids = |s: &mut Node, f: &mut dyn FnMut(&mut Node, usize)| for i in 0..s.ch.len() { let mut c = std::mem::replace(&mut s.ch[i], blank()); if c.v != Vis::Gone { f(&mut c, i) } s.ch[i] = c };
        let sw = self.idx.min(self.ch.len().max(1) - 1);
        let (ty, ds) = (self.t.clone(), self.ds);
        match ty.as_str() {
            "CanvasPanel" => {
                let mut o: Vec<usize> = (0..self.ch.len()).collect();
                o.sort_by_key(|i| self.ch[*i].s.z);
                for i in o {
                    let mut c = std::mem::replace(&mut self.ch[i], blank());
                    if c.v != Vis::Gone {
                        let q = c.s.c.unwrap_or([0.0, 0.0, 100.0, 30.0]);
                        let sz = if c.s.auto { c.ds } else { vec2(q[2], q[3]) };
                        let g = |a0: f32, a1: f32, o: f32, l: f32, p: f32, e: f32, d: f32, al: f32| if a0 == a1 { (o + l * a0 + p - d * al, d) } else { (o + l * a0 + p, l * (a1 - a0) - p - e) };
                        let (x, w) = g(c.s.an[0], c.s.an[2], r.x, r.w, q[0], q[2], sz.x, c.s.al[0]);
                        let (y, h) = g(c.s.an[1], c.s.an[3], r.y, r.h, q[1], q[3], sz.y, c.s.al[1]);
                        let mut z = Rect::new(x, y, w, h);
                        let whole = crate::game::design();
                        if whole.w > 1921.0 && c.s.an[0] == 0.0 && c.s.an[2] == 1.0 {
                            // plain dark overlays cover the whole screen; the hands keep their aspect ratio at their side
                            let flat = c.t == "BackgroundBlur" || c.t == "Image" && c.film.is_none() && c.tex.is_none() && c.b.as_ref().is_none_or(|b| b.img.is_empty() && b.mat.is_empty());
                            if flat && w == 1920.0 && h >= 1080.0 { z = whole }
                            else if r.w > 1921.0 && (q[0].abs() > 200.0 || q[2].abs() > 200.0) { z.w -= r.w - 1920.0; if q[0] > 0.0 { z.x += r.w - 1920.0 } }
                        }
                        c.draw(z, m, a, t2, hot, cx);
                    }
                    self.ch[i] = c;
                }
            }
            "VerticalBox" | "HorizontalBox" | "ScrollBox" => {
                let hz = ty == "HorizontalBox";
                let (mut used, mut fills) = (0.0, 0.0);
                for c in self.ch.iter().filter(|c| c.v != Vis::Gone) { let q = c.ds + pad(&c.s); if c.s.fill > 0.0 && ty != "ScrollBox" { fills += c.s.fill; used += if hz { c.s.pad[0] + c.s.pad[2] } else { c.s.pad[1] + c.s.pad[3] } } else { used += if hz { q.x } else { q.y } } }
                let left = ((if hz { r.w } else { r.h }) - used).max(0.0);
                let mut at = if hz { r.x } else { r.y - self.scroll };
                kids(self, &mut |c, _| {
                    let q = c.ds + pad(&c.s);
                    let l = if c.s.fill > 0.0 && ty != "ScrollBox" { left * c.s.fill / fills + if hz { c.s.pad[0] + c.s.pad[2] } else { c.s.pad[1] + c.s.pad[3] } } else if hz { q.x } else { q.y };
                    let area = if hz { Rect::new(at, r.y, l, r.h) } else { Rect::new(r.x, at, r.w, l) };
                    if ty != "ScrollBox" || (at + l > r.y - 2.0 && at < r.y + r.h - l * 0.4) { let z = place(&c.s, c.ds, area); c.draw(z, m, a, t2, hot, cx) }
                    at += l;
                });
            }
            "WidgetSwitcher" => kids(self, &mut |c, i| if i == sw { let z = place(&c.s, c.ds, r); c.draw(z, m, a, t2, hot, cx) }),
            "UniformGridPanel" => {
                let (rows, cols) = self.ch.iter().filter(|c| c.v != Vis::Gone).fold((1, 1), |a, c| (a.0.max(c.s.row + 1), a.1.max(c.s.col + 1)));
                let (w, h, g) = (r.w / cols as f32, r.h / rows as f32, self.grid_pad());
                kids(self, &mut |c, _| { let z = place(&c.s, c.ds, Rect::new(r.x + c.s.col as f32 * w + g.x / 2.0, r.y + c.s.row as f32 * h + g.y / 2.0, w - g.x, h - g.y)); c.draw(z, m, a, t2, hot, cx) });
            }
            "ScaleBox" => {
                let st = self.p["Stretch"].as_str().unwrap_or("ScaleToFit").to_string();
                let dir = self.p["StretchDirection"].as_str().unwrap_or("").to_string();
                kids(self, &mut |c, _| {
                    let d = c.ds.max(vec2(1.0, 1.0));
                    let (kx, ky) = (r.w / d.x, r.h / d.y);
                    let mut k = match st.as_str() { "ScaleToFill" => kx.max(ky), "ScaleToFitX" => kx, "ScaleToFitY" => ky, "None" => 1.0, "Fill" => 1.0, _ => kx.min(ky) };
                    if dir == "DownOnly" { k = k.min(1.0) }
                    if dir == "UpOnly" { k = k.max(1.0) }
                    let s = Slot { pad: [0.0; 4], ha: if c.s.ha == 'F' { 'C' } else { c.s.ha }, va: if c.s.va == 'F' { 'C' } else { c.s.va }, ..Default::default() };
                    let z = place(&s, d * k, r);
                    let m2 = m * Mat4::from_translation(vec3(z.x, z.y, 0.0)) * Mat4::from_scale(vec3(k, k, 1.0));
                    c.draw(Rect::new(0.0, 0.0, d.x, d.y), m2, a, t2, hot, cx);
                });
            }
            "ProgressBar" => {
                unsafe { get_internal_gl().quad_gl.push_model_matrix(m) }
                let c = color(&self.p["FillColorAndOpacity"]).unwrap_or([0.0, 0.5, 1.0, 1.0]);
                gfx::round_rect(r, 4.0, mul([0.26, 0.25, 0.27, 1.0]));
                if self.k_fill > 0.0 { gfx::round_rect(Rect::new(r.x, r.y, (r.w * self.k_fill.min(1.0)).max(8.0), r.h), 4.0, mul(c)) }
                unsafe { get_internal_gl().quad_gl.pop_model_matrix() }
            }
            "Slider" => {
                unsafe { get_internal_gl().quad_gl.push_model_matrix(m) }
                if self.p["Orientation"] != "Orient_Vertical" {
                    let y = r.y + r.h / 2.0;
                    let k = self.k_fill.clamp(0.0, 1.0);
                    gfx::round_rect(Rect::new(r.x, y - 3.0, r.w, 6.0), 3.0, mul([0.45, 0.45, 0.45, 1.0]));
                    gfx::round_rect(Rect::new(r.x + k * (r.w - 14.0), y - 14.0, 14.0, 28.0), 5.0, mul(color(&self.p["SliderHandleColor"]).unwrap_or([0.0, 0.8, 0.3, 1.0])));
                } else {
                    let (x, k) = (r.x + r.w / 2.0, self.k_fill.clamp(0.0, 1.0));
                    gfx::round_rect(Rect::new(x - 3.0, r.y, 6.0, r.h), 3.0, mul(color(&self.p["SliderBarColor"]).unwrap_or([0.45, 0.45, 0.45, 1.0])));
                    gfx::round_rect(Rect::new(x - 12.0, r.y + k * (r.h - 40.0), 24.0, 40.0), 6.0, mul(color(&self.p["SliderHandleColor"]).unwrap_or([0.0, 0.9, 0.45, 1.0])));
                }
                unsafe { get_internal_gl().quad_gl.pop_model_matrix() }
            }
            _ => kids(self, &mut |c, _| { let z = place(&c.s, c.ds, r); c.draw(z, m, a, t2, hot, cx) }),
        }
        let _ = ds;
        cx.path.pop();
    }
}
fn blank() -> Node { thread_local! { static B: Node = Node::parse(&Value::Null); } B.with(|b| b.clone()) }

impl Tree {
    pub fn new(name: &str) -> Tree { Tree { root: Node::parse(&serde_json::json!({"n": name, "t": name})), over: vec![], hot: String::new(), click: vec![], alpha: 1.0, dummy: blank(), m: Mat4::IDENTITY, lit: (String::new(), 0.0) } }
    /// The part with this name ("Outer/Inner" narrows it down); a missing part is ignored.
    pub fn n(&mut self, path: &str) -> &mut Node { if self.root.at(path).is_some() { return self.root.at(path).unwrap() } self.dummy = blank(); &mut self.dummy }
    pub fn text(&mut self, path: &str, s: &str) { let n = self.n(path); if n.t.starts_with("WB_") { if let Some(t) = n.first_text() { t.x = s.into() } } else { n.x = s.into() } }
    /// Lays the screen out over `area` and draws it.
    pub fn draw(&mut self, area: Rect, p: Pointer) {
        // on a wide screen, windows stay 16:9 in the centre; elements anchored to the edges may use the full width
        let area = if area.w > 1921.0 && area == crate::game::design() && !matches!(self.root.n.as_str(), "WB_MainGame" | "WB_Choise" | "WB_ChoiseSimple" | "WB_MainGame_BeforeStart_V2" | "WB_InteractInputButton" | "WB_SearchLevelRoundBanner") { crate::game::stage() } else { area };
        self.click.clear();
        if self.alpha <= 0.0 { self.over.clear(); return }
        self.root.measure();
        let mut cx = Ctx { p, over: &mut self.over, hits: vec![], path: vec![], hot: String::new(), lit: if get_time() < self.lit.1 { self.lit.0.clone() } else { String::new() } };
        self.root.draw(area, self.m, self.alpha, [1.0; 4], 0, &mut cx);
        let (hits, hot) = (cx.hits, cx.hot);
        let top = hits.iter().rev().find(|h| h.1).map(|h| h.0.clone());
        self.hot = hot;
        self.over.clear();
        if let Some(t) = top { if p.hover || p.down || p.released { self.over.push(t.clone()) } if p.down || p.released { self.lit = (t.clone(), get_time() + 0.14) } if p.released { self.click = t.split('/').map(|s| s.to_string()).collect() } }
    }
    /// True while the pointer is over (or pressing) something inside this part.
    pub fn on(&self, n: &str) -> bool { self.over.iter().any(|o| o.split('/').any(|p| p == n)) }
    pub fn clicked(&self, n: &str) -> bool { self.click.iter().any(|c| c == n) }
    pub fn rect_of(&mut self, n: &str) -> Rect { self.n(n).seen }
}
