// SPDX-License-Identifier: GPL-3.0-only
//! Image, text and video drawing on top of macroquad.
use crate::{bc, fs};
use ab_glyph::{Font, FontVec, GlyphId, ScaleFont};
use macroquad::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

/// `at`: part of the full image that is stored (x, y, width, height from 0 to 1); the rest is transparent.
pub struct Raw { pub w: usize, pub h: usize, pub layers: usize, pub px: Vec<u8>, pub at: [f32; 4] }
const ALL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
fn unpack(name: &str) -> Option<(u8, usize, usize, usize, Vec<u8>)> {
    let d = fs::read(&format!("tex/{name}.tx"))?;
    if d.len() < 16 || &d[..2] != b"TZ" { return None }
    let u16_ = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]) as usize;
    Some((d[2], d[3].max(1) as usize, u16_(4), u16_(6), miniz_oxide::inflate::decompress_to_vec_zlib(&d[12..]).ok()?))
}
/// One layer of a hand animation ("name#3"): removes the green background and crops the transparent border.
fn cut_out(f: u8, w: usize, h: usize, d: &[u8], trim: bool) -> Raw {
    let mut px = bc::decode(f, w, h, d);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (y, row) in px.chunks_exact_mut(w * 4).enumerate() { for (x, p) in row.chunks_exact_mut(4).enumerate() {
        let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
        let e = g - r.max(b);
        if e > 14 { p[3] = (255 - ((e - 14) * 255 / 46).min(255)) as u8; p[1] = (r.max(b) + 5).min(255) as u8 }
        if p[3] > 0 { x0 = x0.min(x); x1 = x1.max(x + 1); y0 = y0.min(y); y1 = y1.max(y + 1) }
    } }
    if !trim || x1 <= x0 { return Raw { w, h, layers: 1, px, at: ALL } }
    let (x0, y0, x1, y1) = (x0.saturating_sub(4), y0.saturating_sub(4), (x1 + 4).min(w), (y1 + 4).min(h));
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut o = Vec::with_capacity(cw * ch * 4);
    for y in y0..y1 { o.extend_from_slice(&px[(y * w + x0) * 4..(y * w + x1) * 4]) }
    Raw { w: cw, h: ch, layers: 1, px: o, at: [x0 as f32 / w as f32, y0 as f32 / h as f32, cw as f32 / w as f32, ch as f32 / h as f32] }
}
/// Loads one image; texture arrays are stacked vertically.
pub fn load_raw(name: &str) -> Option<Raw> {
    let (f, layers, w, h, x) = unpack(name)?;
    let n = x.len() / layers;
    let mut px = Vec::with_capacity(w * h * 4 * layers);
    for l in 0..layers { px.extend_from_slice(&bc::decode(f, w, h, &x[l * n..(l + 1) * n])) }
    Some(Raw { w, h, layers, px, at: ALL })
}
impl Raw {
    pub fn half(&self) -> Raw {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h { for x in 0..w { for c in 0..4 {
            let p = |a: usize, b: usize| self.px[(b.min(self.h - 1) * self.w + a.min(self.w - 1)) * 4 + c] as u32;
            px[(y * w + x) * 4 + c] = ((p(x * 2, y * 2) + p(x * 2 + 1, y * 2) + p(x * 2, y * 2 + 1) + p(x * 2 + 1, y * 2 + 1) + 2) / 4) as u8;
        } } }
        Raw { w, h, layers: 1, px, at: ALL }
    }
    /// Bleeds the colour of visible pixels into transparent neighbours, so scaled images have no dark edge.
    fn texture(&self) -> Texture2D { let t = Texture2D::from_rgba8(self.w as u16, (self.h * self.layers) as u16, &self.px); t.set_filter(FilterMode::Linear); t }
}

struct Slot { t: Option<Texture2D>, bytes: usize, used: u64, at: [f32; 4], fresh: bool }
struct Tex { map: HashMap<String, Slot>, bytes: usize, tick: u64, tx: Sender<(String, Option<Raw>)>, rx: Receiver<(String, Option<Raw>)>, wait: HashMap<String, ()> }
#[derive(Hash, PartialEq, Eq, Clone, Copy)]
struct Key(u8, u16, u16);
#[derive(Clone, Copy)]
struct Glyph { x: f32, y: f32, w: f32, h: f32, ox: f32, oy: f32 }
struct Text { fonts: Vec<Option<Option<FontVec>>>, map: HashMap<Key, Option<Glyph>>, img: Image, tex: Option<Texture2D>, x: u16, y: u16, row: u16, lang: String }
thread_local! {
    static TEX: RefCell<Option<Tex>> = const { RefCell::new(None) };
    static TXT: RefCell<Option<Text>> = const { RefCell::new(None) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static VID: RefCell<Option<Material>> = const { RefCell::new(None) };
    static MATS: RefCell<HashMap<String, Material>> = RefCell::new(HashMap::new());
}
const BUDGET: usize = if cfg!(target_os = "android") { 330_000_000 } else { 700_000_000 };
fn with_tex<R>(f: impl FnOnce(&mut Tex) -> R) -> R {
    TEX.with(|t| { let mut t = t.borrow_mut(); f(t.get_or_insert_with(|| { let (tx, rx) = channel(); Tex { map: HashMap::new(), bytes: 0, tick: 0, tx, rx, wait: HashMap::new() } })) })
}
impl Tex {
    fn put(&mut self, name: String, r: Option<Raw>) {
        let b = r.as_ref().map(|r| r.px.len()).unwrap_or(0);
        let _l = crate::phone::late("send", &name);
        self.bytes += b;
        let at = r.as_ref().map_or(ALL, |r| r.at);
        self.map.insert(name, Slot { t: r.map(|r| r.texture()), bytes: b, used: self.tick, at, fresh: true });
        while self.bytes > BUDGET {
            let Some(o) = self.map.iter().filter(|s| s.1.bytes > 0 && s.1.used + 2 < self.tick).min_by_key(|s| s.1.used).map(|s| s.0.clone()) else { break };
            self.bytes -= self.map.remove(&o).unwrap().bytes;
        }
    }
}
/// Returns the image, loading it immediately if needed.
pub fn tex(name: &str) -> Option<Texture2D> { tex_at(name).map(|x| x.0) }
/// The image and the part of the full image it covers.
pub fn tex_at(name: &str) -> Option<(Texture2D, [f32; 4])> {
    if name.is_empty() { return None }
    let (r, fresh) = with_tex(|t| {
        if !t.map.contains_key(name) {
            let _l = crate::phone::late(if t.wait.contains_key(name) { "wait for" } else { "read" }, name);
            if !t.wait.contains_key(name) && name.contains('#') { t.ask(name) }
            if t.wait.contains_key(name) {
                while let Ok((n, r)) = t.rx.recv() { t.wait.remove(&n); let hit = n == name; if !t.map.contains_key(&n) { t.put(n, r) } if hit { break } }
            } else { let r = load_raw(name); t.put(name.into(), r) }
        }
        let k = t.tick;
        t.map.get_mut(name).map_or((None, false), |s| { s.used = k; (s.t.clone().map(|x| (x, s.at)), std::mem::take(&mut s.fresh)) })
    });
    // preload the next frames of an animation
    if fresh && r.is_some() { if let Some((a, n)) = name.rsplit_once('_') { if n.len() == 4 { if let Ok(k) = n.parse::<u32>() { for i in 1..9 { let q = format!("{a}_{:04}", k + i); if known(&q) { preload(&q) } } } } } }
    r
}
/// Whether an image of this name exists (cached per name).
fn known(name: &str) -> bool {
    thread_local! { static K: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new()); }
    K.with(|k| *k.borrow_mut().entry(name.into()).or_insert_with(|| fs::has(&format!("tex/{name}.tx"))))
}
impl Tex {
    /// Requests an image in the background; all layers of a hand animation are decoded together, once.
    fn ask(&mut self, name: &str) {
        if self.map.contains_key(name) || self.wait.contains_key(name) { return }
        let tx = self.tx.clone();
        if let Some((n, _)) = name.split_once('#') {
            let Some(d) = fs::head(&format!("tex/{n}.tx")) else { self.put(name.into(), None); return };
            let l: Vec<usize> = (0..d[3] as usize).filter(|i| { let q = format!("{n}#{i}"); !self.map.contains_key(&q) && !self.wait.contains_key(&q) }).collect();
            for i in &l { self.wait.insert(format!("{n}#{i}"), ()); }
            let n = n.to_string();
            pool(Box::new(move || {
                let x = unpack(&n);
                for i in l {
                    let r = x.as_ref().and_then(|(f, c, w, h, d)| { let z = d.len() / c; Some(cut_out(*f, *w, *h, d.get(i * z..(i + 1) * z)?, n.starts_with("T2DArray"))) });
                    let _ = tx.send((format!("{n}#{i}"), r));
                }
            }));
        } else {
            self.wait.insert(name.into(), ());
            let n = name.to_string();
            pool(Box::new(move || { let r = load_raw(&n); let _ = tx.send((n, r)); }));
        }
    }
}
/// Starts loading an image in the background.
pub fn preload(name: &str) { if !name.is_empty() { with_tex(|t| t.ask(name)) } }
pub fn ready(name: &str) -> bool { with_tex(|t| !t.wait.contains_key(name)) }
pub fn pool(job: Box<dyn FnOnce() + Send>) {
    use std::sync::{Arc, Mutex, OnceLock};
    static P: OnceLock<Sender<Box<dyn FnOnce() + Send>>> = OnceLock::new();
    let _ = P.get_or_init(|| {
        let (tx, rx) = channel::<Box<dyn FnOnce() + Send>>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..3 { let rx = rx.clone(); std::thread::spawn(move || loop { let j = rx.lock().unwrap().recv(); match j { Ok(j) => j(), Err(_) => break } }); }
        tx
    }).send(job);
}
pub fn begin_frame() {
    with_tex(|t| { t.tick += 1; let mut n = 0; while n < 3 { let Ok((k, r)) = t.rx.try_recv() else { break }; t.wait.remove(&k); if !t.map.contains_key(&k) { t.put(k, r) } n += 1 } })
}

pub fn srgb(c: [f32; 4]) -> Color {
    let g = |v: f32| if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.min(1.0).powf(1.0 / 2.4) - 0.055 };
    Color::new(g(c[0]), g(c[1]), g(c[2]), c[3].clamp(0.0, 1.0))
}
pub fn fade(c: Color, a: f32) -> Color { Color::new(c.r, c.g, c.b, c.a * a) }
/// Screen pixels per design unit (needed for sharp text).
pub fn set_scale(s: f32) { SCALE.with(|v| v.set(s)) }
pub fn scale() -> f32 { SCALE.with(|v| v.get()) }

pub fn img(t: &Texture2D, r: Rect, c: Color) { draw_texture_ex(t, r.x, r.y, c, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), ..Default::default() }) }
pub fn img_part(t: &Texture2D, r: Rect, s: Rect, c: Color) { draw_texture_ex(t, r.x, r.y, c, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), source: Some(s), ..Default::default() }) }
pub fn nine(t: &Texture2D, r: Rect, m: [f32; 4], c: Color) {
    let (w, h) = (t.width(), t.height());
    let (ml, mt, mr, mb) = (m[0] * w, m[1] * h, m[2] * w, m[3] * h);
    let k = (r.w / (ml + mr).max(1.0)).min(r.h / (mt + mb).max(1.0)).min(1.0);
    let sx = [0.0, ml, w - mr, w];
    let sy = [0.0, mt, h - mb, h];
    let dx = [r.x, r.x + ml * k, r.x + r.w - mr * k, r.x + r.w];
    let dy = [r.y, r.y + mt * k, r.y + r.h - mb * k, r.y + r.h];
    for j in 0..3 { for i in 0..3 {
        let (sw, sh, dw, dh) = (sx[i + 1] - sx[i], sy[j + 1] - sy[j], dx[i + 1] - dx[i], dy[j + 1] - dy[j]);
        if sw > 0.0 && sh > 0.0 && dw > 0.0 && dh > 0.0 { img_part(t, Rect::new(dx[i], dy[j], dw, dh), Rect::new(sx[i], sy[j], sw, sh), c) }
    } }
}
pub fn round_rect(r: Rect, q: f32, c: Color) {
    let q = q.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    if q < 0.5 { draw_rectangle(r.x, r.y, r.w, r.h, c); return }
    let mut p = vec![];
    for (cx, cy, a) in [(r.x + r.w - q, r.y + r.h - q, 0.0f32), (r.x + q, r.y + r.h - q, 90.0), (r.x + q, r.y + q, 180.0), (r.x + r.w - q, r.y + q, 270.0)] {
        for i in 0..=8 { let t = (a + i as f32 * 11.25).to_radians(); p.push(vec2(cx + t.cos() * q, cy + t.sin() * q)) }
    }
    let o = vec2(r.x + r.w / 2.0, r.y + r.h / 2.0);
    for i in 0..p.len() { draw_triangle(o, p[i], p[(i + 1) % p.len()], c) }
}

/// A filled circle with a smooth edge.
pub fn disc(c: Vec2, r: f32, col: Color) { draw_poly(c.x, c.y, 48, r, 0.0, col) }
pub fn ring(c: Vec2, r: f32, w: f32, col: Color) { draw_poly_lines(c.x, c.y, 48, r, 0.0, w, col) }
/// Applies an italic slant to everything drawn by `f`, around the line at height `y`.
pub fn slanted(k: f32, y: f32, f: impl FnOnce()) {
    let m = Mat4::from_cols(vec4(1.0, 0.0, 0.0, 0.0), vec4(-k, 1.0, 0.0, 0.0), vec4(0.0, 0.0, 1.0, 0.0), vec4(k * y, 0.0, 0.0, 1.0));
    unsafe { get_internal_gl().quad_gl.push_model_matrix(m) }
    f();
    unsafe { get_internal_gl().quad_gl.pop_model_matrix() }
}

// ---- text ----
const FILES: [&str; 24] = ["Oswald-Medium", "MinSans-SemiBold", "MiSansThai-Demibold", "NotoSansSymbols", "NotoEmoji", "NotoSerifTibetan", "ShipporiAntiqueB1-Regular", "MiSans-Demibold", "MiSansTC-Demibold",
    "NotoSerif-Black", "NotoSerifJP-Black", "NotoSerifSC-Black", "NotoSerifTC-Black", "NotoSerifKR-Black", "NotoSerifThai-Black", "Amarante-Regular", "Jupiteroid-Bold", "promptfont", "MiSans-Normal", "Jupiteroid-BoldItalic", "Jupiteroid-Italic", "Jupiteroid-Light", "Jupiteroid-LightItalic", "Jupiteroid-Regular"];
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Face { #[default] Main, Heading, Amarante, Prompt, Mi }
impl Face {
    pub fn of(s: &str) -> Face { match s { "Font_Heading" => Face::Heading, "Amarante-Regular_Font" => Face::Amarante, "promptfont_Font" => Face::Prompt, "MiSans-Demibold_Font" => Face::Mi, _ => Face::Main } }
    fn chain(self, lang: &str) -> &'static [u8] {
        match (self, lang) {
            (Face::Amarante, _) => &[15, 0, 7, 1, 3], (Face::Prompt, _) => &[17, 0, 7], (Face::Mi, _) => &[7, 1, 2, 3],
            (Face::Main, "ja") => &[6, 0, 7, 1, 2, 3, 4, 5], (Face::Main, "zh-hans") => &[7, 0, 1, 2, 3, 4, 5], (Face::Main, "zh-hant") => &[8, 7, 0, 1, 2, 3, 4, 5],
            (Face::Main, _) => &[0, 1, 2, 7, 6, 3, 4, 5],
            (Face::Heading, "ja") => &[10, 9, 3], (Face::Heading, "zh-hans") => &[11, 9, 3], (Face::Heading, "zh-hant") => &[12, 11, 9, 3], (Face::Heading, "ko") => &[13, 9, 3], (Face::Heading, "th") => &[14, 9, 3],
            (Face::Heading, _) => &[9, 10, 13, 14, 3],
        }
    }
}
const ATLAS: u16 = 2048;
impl Text {
    fn font(&mut self, i: u8) -> Option<&FontVec> {
        let s = &mut self.fonts[i as usize];
        if s.is_none() { *s = Some(fs::read(&format!("font/{}.ttf", FILES[i as usize])).and_then(|d| FontVec::try_from_vec(d).ok())) }
        s.as_ref().unwrap().as_ref()
    }
    fn pick(&mut self, face: Face, c: char) -> (u8, GlyphId) {
        let lang = self.lang.clone();
        let ch = face.chain(&lang);
        for &f in ch { if let Some(x) = self.font(f) { let g = x.glyph_id(c); if g.0 != 0 { return (f, g) } } }
        (ch[0], GlyphId(0))
    }
    fn em(f: &FontVec, px: f32) -> f32 { px * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0) }
    fn glyph(&mut self, f: u8, g: GlyphId, px: u16) -> Option<Glyph> {
        let k = Key(f, g.0, px);
        if let Some(x) = self.map.get(&k) { return *x }
        let o = { let x = self.font(f)?; x.outline_glyph(g.with_scale(Text::em(x, px as f32))) };
        let r = o.and_then(|o| {
            let b = o.px_bounds();
            let (w, h) = (b.width().ceil() as u16 + 2, b.height().ceil() as u16 + 2);
            if w > ATLAS || h > ATLAS { return None }
            if self.x + w > ATLAS { self.x = 0; self.y += self.row; self.row = 0 }
            if self.y + h > ATLAS { self.map.clear(); self.x = 0; self.y = 0; self.row = 0; self.img = Image::gen_image_color(ATLAS, ATLAS, Color::new(1.0, 1.0, 1.0, 0.0)); unsafe { get_internal_gl().flush() } if let Some(t) = &self.tex { t.update(&self.img) } }
            let (ax, ay) = (self.x, self.y);
            let mut part = Image::gen_image_color(w, h, Color::new(1.0, 1.0, 1.0, 0.0));
            o.draw(|x, y, c| part.set_pixel(x + 1, y + 1, Color::new(1.0, 1.0, 1.0, c.min(1.0))));
            for y in 0..h as u32 { for x in 0..w as u32 { self.img.set_pixel(ax as u32 + x, ay as u32 + y, part.get_pixel(x, y)) } }
            if let Some(t) = &self.tex { t.update_part(&part, ax as i32, ay as i32, w as i32, h as i32) }
            self.x += w;
            self.row = self.row.max(h);
            Some(Glyph { x: ax as f32, y: ay as f32, w: w as f32, h: h as f32, ox: b.min.x - 1.0, oy: b.min.y - 1.0 })
        });
        self.map.insert(k, r);
        r
    }
}
fn with_txt<R>(f: impl FnOnce(&mut Text) -> R) -> R {
    TXT.with(|t| {
        let mut t = t.borrow_mut();
        let t = t.get_or_insert_with(|| {
            let img = Image::gen_image_color(ATLAS, ATLAS, Color::new(1.0, 1.0, 1.0, 0.0));
            let tex = Texture2D::from_image(&img);
            tex.set_filter(FilterMode::Linear);
            Text { fonts: FILES.iter().map(|_| None).collect(), map: HashMap::new(), img, tex: Some(tex), x: 0, y: 0, row: 0, lang: "en".into() }
        });
        f(t)
    })
}
pub fn set_text_language(l: &str) { with_txt(|t| t.lang = l.into()) }
/// (line height, baseline from the top) of a font at a pixel size.
pub fn metrics(face: Face, px: f32) -> (f32, f32) {
    with_txt(|t| { let l = t.lang.clone(); let f = face.chain(&l)[0]; match t.font(f) { Some(x) => { let s = x.as_scaled(Text::em(x, px)); (s.height(), s.ascent()) } None => (px * 1.4, px * 1.1) } })
}
pub fn width(s: &str, face: Face, px: f32) -> f32 {
    with_txt(|t| s.chars().map(|c| { let (f, g) = t.pick(face, c); t.font(f).map(|x| x.as_scaled(Text::em(x, px)).h_advance(g)).unwrap_or(0.0) }).sum())
}
/// Draws one line with its top left corner at (x, y).
pub fn text(s: &str, x: f32, y: f32, face: Face, px: f32, col: Color, outline: Option<(f32, Color)>) {
    if let Some((w, c)) = outline { if w > 0.0 { for i in 0..12 { let a = i as f32 * std::f32::consts::TAU / 12.0; line(s, x + a.cos() * w, y + a.sin() * w, face, px, c) } } }
    line(s, x, y, face, px, col)
}
fn line(s: &str, x: f32, y: f32, face: Face, px: f32, col: Color) {
    if col.a <= 0.0 { return }
    let (_, asc) = metrics(face, px);
    let k = scale().max(0.1);
    let rp = (px * k).round().clamp(6.0, 400.0);
    let z = px / rp;
    with_txt(|t| {
        let mut p = x;
        let glyphs: Vec<_> = s.chars().map(|c| t.pick(face, c)).collect();
        for (f, g) in glyphs {
            if let Some(q) = t.glyph(f, g, rp as u16) {
                if let Some(tx) = &t.tex { draw_texture_ex(tx, p + q.ox * z, y + asc + q.oy * z, col, DrawTextureParams { dest_size: Some(vec2(q.w * z, q.h * z)), source: Some(Rect::new(q.x, q.y, q.w, q.h)), ..Default::default() }) }
            }
            p += t.font(f).map(|x| x.as_scaled(Text::em(x, px)).h_advance(g)).unwrap_or(0.0);
        }
    })
}
/// Splits text into lines no wider than `w`; languages without spaces may break anywhere.
pub fn wrap(s: &str, face: Face, px: f32, w: f32) -> Vec<String> {
    let mut out = vec![];
    for l in s.replace('\r', "").split('\n') {
        if w <= 0.0 || width(l, face, px) <= w { out.push(l.to_string()); continue }
        let mut cur = String::new();
        let mut parts: Vec<String> = vec![];
        for c in l.chars() {
            let wide = c as u32 >= 0x2E80;
            match parts.last_mut() { Some(p) if !wide && !p.ends_with(' ') && !p.chars().last().is_some_and(|d| d as u32 >= 0x2E80) => p.push(c), Some(p) if "、。，．！？」』）…・ーっゃゅょッャュョ".contains(c) => p.push(c), _ => parts.push(c.to_string()) }
        }
        for p in parts {
            if !cur.is_empty() && width(&(cur.clone() + p.trim_end()), face, px) > w { out.push(cur.trim_end().to_string()); cur.clear() }
            cur += &p;
        }
        out.push(cur);
    }
    out
}

// ---- video and effects ----
const VS: &str = "#version 100
attribute vec3 position; attribute vec2 texcoord; attribute vec4 color0;
varying highp vec2 uv; varying lowp vec4 color;
uniform mat4 Model; uniform mat4 Projection;
void main(){ gl_Position = Projection * Model * vec4(position, 1); color = color0 / 255.0; uv = texcoord; }";
pub const YUV: &str = "vec3 yuv(highp vec2 p){ float y = (texture2D(TexY, p).a - 0.0627) * 1.1644; float u = texture2D(TexU, p).a - 0.502; float v = texture2D(TexV, p).a - 0.502;
 return clamp(vec3(y + 1.7927 * v, y - 0.2132 * u - 0.5329 * v, y + 2.1124 * u), 0.0, 1.0); }
vec4 key(vec3 c){ float g = c.g - max(c.r, c.b); float a = 1.0 - smoothstep(0.06, 0.24, g); c.g = min(c.g, max(c.r, c.b) + 0.02); return vec4(c, a); }";
fn video_material() -> Option<Material> {
    VID.with(|v| {
        let mut v = v.borrow_mut();
        if v.is_none() {
            let fs = format!("#version 100\nprecision mediump float; varying highp vec2 uv; varying lowp vec4 color; uniform sampler2D Texture; uniform sampler2D TexY; uniform sampler2D TexU; uniform sampler2D TexV; uniform float Key;\n{YUV}\nvoid main(){{ vec4 c = vec4(yuv(uv), 1.0); if (Key > 0.5) c = key(c.rgb); gl_FragColor = c * color; }}");
            match load_material(ShaderSource::Glsl { vertex: VS, fragment: &fs }, MaterialParams { uniforms: vec![UniformDesc::new("Key", UniformType::Float1)], textures: vec!["TexY".into(), "TexU".into(), "TexV".into()], pipeline_params: blend() }) { Ok(m) => *v = Some(m), Err(e) => eprintln!("film shader: {e:?}") }
        }
        v.clone()
    })
}
fn blend() -> PipelineParams {
    use miniquad::*;
    PipelineParams { color_blend: Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), alpha_blend: Some(BlendState::new(Equation::Add, BlendFactor::One, BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), ..Default::default() }
}
pub fn film(v: &crate::video::Video, r: Rect, key: bool, c: Color) {
    let (Some(t), Some(m)) = (v.tex, video_material()) else { return };
    for (n, i) in [("TexY", 0), ("TexU", 1), ("TexV", 2)] { m.set_texture(n, Texture2D::from_miniquad_texture(t[i])) }
    m.set_uniform("Key", if key { 1f32 } else { 0.0 });
    gl_use_material(&m);
    draw_texture_ex(&Texture2D::from_miniquad_texture(t[0]), r.x, r.y, c, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), ..Default::default() });
    gl_use_default_material();
}
/// Draws the part `s` (0..1) of a video frame.
pub fn film_part(v: &crate::video::Video, r: Rect, s: Rect, key: bool, c: Color) {
    let (Some(t), Some(m)) = (v.tex, video_material()) else { return };
    if r.w <= 0.0 || r.h <= 0.0 || s.w <= 0.0 || s.h <= 0.0 { return }
    for (n, i) in [("TexY", 0), ("TexU", 1), ("TexV", 2)] { m.set_texture(n, Texture2D::from_miniquad_texture(t[i])) }
    m.set_uniform("Key", if key { 1f32 } else { 0.0 });
    gl_use_material(&m);
    let y = Texture2D::from_miniquad_texture(t[0]);
    let (w, h) = (y.width(), y.height());
    draw_texture_ex(&y, r.x, r.y, c, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), source: Some(Rect::new(s.x * w, s.y * h, s.w * w, s.h * h)), ..Default::default() });
    gl_use_default_material();
}
/// Zoom of the painted border in each frame of the card videos (1 = at rest), measured from the videos: it closes in at the start and opens again at the end.
fn frame_zoom(name: &str, k: usize) -> f32 {
    const IN: [f32; 21] = [1.37, 1.245, 1.194, 1.163, 1.134, 1.112, 1.094, 1.079, 1.067, 1.055, 1.045, 1.037, 1.030, 1.024, 1.018, 1.013, 1.010, 1.007, 1.004, 1.003, 1.001];
    const OUT: [f32; 21] = [1.007, 1.027, 1.050, 1.077, 1.104, 1.132, 1.163, 1.189, 1.214, 1.240, 1.266, 1.292, 1.313, 1.328, 1.349, 1.364, 1.375, 1.385, 1.395, 1.41, 1.45];
    let end = match name { "T_PLAYER_BELL_A" | "T_PLAYER_HAMMER_A" | "T_PLAYER_ICEPICK_A" | "T_PLAYER_LIGHTER_A" => 60, "T_PLAYER_DOPING_A" => 79, "T_PLAYER_PRAY_A" | "T_PLAYER_PRAY_SOUL_A" => 76, "T_PLAYER_SOTTOKISS_A" => 257, "T_PLAYER_RESETDRAM_A" => 100, "T_PLAYER_TWOHAND_A" => 96, _ => usize::MAX };
    if k < IN.len() { IN[k] } else if k < end { 1.0 } else { OUT[(k - end).min(OUT.len() - 1)] }
}
/// Draws a card video on a screen wider than 16:9: its painted border surrounds the whole screen (corners and middle ornament keep their shape, only the plain bars are stretched),
/// and the content fills the inside without distortion.
pub fn framed_film(v: &crate::video::Video, d: Rect) {
    let z = frame_zoom(&v.name, v.frame_no);
    let (fw, fh) = (1920.0, 1080.0);
    let l = ((480.0 - 403.0 * z) / 960.0).max(0.0);
    let t = ((270.0 - 193.5 * z) / 540.0).max(0.0);
    let (x0, y0) = (d.x + l * fw, d.y + t * fh);
    let (x1, y1) = (d.x + d.w - l * fw, d.y + d.h - t * fh);
    // the content, slightly larger so that it reaches under the border
    let k = (x1 - x0) / ((1.0 - 2.0 * l) * fw);
    let see = (y1 - y0) / (fh * k);
    let from = t + (1.0 - 2.0 * t - see) * if v.name == "T_PLAYER_PRAY_A" { 0.5 } else { 0.3 };
    film_part(v, Rect::new(x0, y0, x1 - x0, y1 - y0), Rect::new(l, from, 1.0 - 2.0 * l, see), true, WHITE);
    let half = 0.14 * z;
    let sx = [0.0, l, 0.5 - half, 0.5 + half, 1.0 - l, 1.0];
    let mid = d.x + d.w / 2.0;
    let dx = [d.x, x0, mid - half * fw, mid + half * fw, x1, d.x + d.w];
    for (a, b, sa, sb) in [(d.y, y0, 0.0, t), (y1, d.y + d.h, 1.0 - t, 1.0)] { for i in 0..5 { film_part(v, Rect::new(dx[i], a, dx[i + 1] - dx[i], b - a), Rect::new(sx[i], sa, sx[i + 1] - sx[i], sb - sa), true, WHITE) } }
    for i in [0, 4] { film_part(v, Rect::new(dx[i], y0, dx[i + 1] - dx[i], y1 - y0), Rect::new(sx[i], t, sx[i + 1] - sx[i], 1.0 - 2.0 * t), true, WHITE) }
}
/// Draws the decorative frame around an area of any width: corners and ornaments keep their shape, the plain bars are stretched.
pub fn wide_frame(t: &Texture2D, d: Rect, c: Color) {
    let (l, top, half) = (0.0802, 0.1417, 0.14);
    let (tw, th, fw) = (t.width(), t.height(), d.h * 16.0 / 9.0);
    let mid = d.x + d.w / 2.0;
    let sx = [0.0, l, 0.5 - half, 0.5 + half, 1.0 - l, 1.0];
    let dx = [d.x, d.x + l * fw, mid - half * fw, mid + half * fw, d.x + d.w - l * fw, d.x + d.w];
    let sy = [0.0, top, 1.0 - top, 1.0];
    for j in 0..3 { for i in 0..5 {
        if j == 1 && i > 0 && i < 4 { continue }
        img_part(t, Rect::new(dx[i], d.y + sy[j] * d.h, dx[i + 1] - dx[i], (sy[j + 1] - sy[j]) * d.h), Rect::new(sx[i] * tw, sy[j] * th, (sx[i + 1] - sx[i]) * tw, (sy[j + 1] - sy[j]) * th), c)
    } }
}
/// A named full-screen shader effect, compiled on first use.
pub fn effect(name: &str, src: &str, uniforms: &[(&str, UniformType)], textures: &[&str]) -> Option<Material> {
    MATS.with(|m| {
        let mut m = m.borrow_mut();
        if !m.contains_key(name) {
            match load_material(ShaderSource::Glsl { vertex: VS, fragment: src }, MaterialParams { uniforms: uniforms.iter().map(|u| UniformDesc::new(u.0, u.1)).collect(), textures: textures.iter().map(|s| s.to_string()).collect(), pipeline_params: blend() }) { Ok(x) => { m.insert(name.to_string(), x); } Err(e) => eprintln!("effect {name}: {e:?}") }
        }
        m.get(name).cloned()
    })
}
/// Scales a w x h image to cover the area, cropping the excess.
pub fn cover(w: f32, h: f32, a: Rect) -> Rect { let k = (a.w / w).max(a.h / h); Rect::new(a.x + (a.w - w * k) / 2.0, a.y + (a.h - h * k) / 2.0, w * k, h * k) }
pub fn contain(w: f32, h: f32, a: Rect) -> Rect { let k = (a.w / w).min(a.h / h); Rect::new(a.x + (a.w - w * k) / 2.0, a.y + (a.h - h * k) / 2.0, w * k, h * k) }
/// A card (225 x 400) that burns from its edge inwards; `k` goes from 0 to 1, then only the last flames and embers are left.
pub fn burn(card: &str, c: Vec2, turn: f32, k: f32, time: f32, seed: f32) {
    let (Some(t), Some(n)) = (tex(card), tex("T_FireNoise")) else { return };
    // colours, widths and noise sizes are the values of the game's own burn materials
    const SRC: &str = "#version 100
precision highp float; varying vec2 uv; varying vec4 color; uniform sampler2D Texture; uniform sampler2D Noise; uniform vec4 A;
float n(vec2 p){ return texture2D(Noise, fract(p)).r; }
vec2 onto(vec2 q){ return (q - 0.5) * vec2(337.5 / 225.0, 560.0 / 400.0) + 0.5; }
// when each point catches fire: first near the border, with an uneven front
float when(vec2 c){ vec2 b = min(c, 1.0 - c) * vec2(0.5625, 1.0); float e = clamp(min(b.x, b.y) * 3.5, 0.0, 1.0); return clamp(e * 0.55 + n(c * vec2(0.5625, 1.0) * 0.68 + A.z) * 0.75 - 0.12, 0.0, 1.0); }
float inside(vec2 c){ vec2 a = step(vec2(0.0), c) * step(c, vec2(1.0)); return a.x * a.y; }
void main(){
  vec2 c = onto(uv); float D = A.x * 1.12; vec3 col = vec3(0.0); float al = 0.0;
  float in0 = inside(c);
  if (in0 > 0.5) {
    vec4 t = texture2D(Texture, c); float d = when(c) - D;
    float ash = 1.0 - smoothstep(0.0, 0.075, d); float heat = 1.0 - smoothstep(0.0, 0.45, d); float glow = 1.0 - smoothstep(0.0, 0.05, d);
    float on = step(0.001, A.x);
    vec3 b = t.rgb + vec3(0.45, 0.09, 0.02) * heat * 0.4 * on;
    b = mix(b, vec3(0.02, 0.008, 0.004), ash * on);
    b += mix(vec3(0.9, 0.16, 0.015), vec3(0.95, 0.45, 0.12), glow) * glow * 3.0 * on;
    al = t.a * step(0.0, d); col = b * al;
  }
  // flames: they rise from the burning edge below this point
  float f = 0.0;
  for (int i = 0; i < 14; i++) {
    float h = float(i) / 14.0 * 0.22;
    float sway = (n(vec2(uv.x * 1.6 + A.z, uv.y * 0.9 + A.y * 1.3)) - 0.5) * h * 0.9;
    vec2 q = onto(uv + vec2(sway, h)); float d = when(q) - D;
    f += inside(q) * exp(-d * d / (2.0 * 0.07 * 0.07)) * (1.0 - h / 0.22);
  }
  float tongue = n(vec2(uv.x * 1.55 + A.z, uv.y * 0.72 + A.y * 1.6)) * 0.65 + n(vec2(uv.x * 4.5, uv.y * 2.5 + A.y * 2.6)) * 0.35;
  f = f / 14.0 * 6.0 * smoothstep(0.18, 0.72, tongue) * A.w;
  vec3 fire = vec3(0.9, 0.16, 0.015) * f * 1.6 + vec3(0.95, 0.45, 0.12) * f * f * 1.6 + vec3(1.0, 0.9, 0.6) * max(f - 0.9, 0.0);
  float fa = clamp(f * 0.35, 0.0, 0.7);
  col = col * (1.0 - fa) + fire; al = al * (1.0 - fa) + fa;
  // embers
  for (int i = 0; i < 9; i++) {
    float j = float(i); vec2 s = fract(vec2(j * 0.381 + A.z, j * 0.618 + A.z * 1.7)); float life = fract(A.y * 1.35 + s.y);
    vec2 p = vec2(0.2 + 0.6 * s.x + sin(A.y * 5.0 + j) * 0.02, 0.8 - 0.35 * s.y - life * 0.45);
    float r = length((uv - p) * vec2(337.5, 560.0)); col += vec3(1.0, 0.5, 0.15) * exp(-r * r / 5.0) * (1.0 - life) * 2.0 * A.w;
  }
  al = clamp(max(al, max(col.r, max(col.g, col.b))), 0.0, 1.0); gl_FragColor = vec4(col / max(al, 0.001), al);
}";
    let Some(m) = effect("burn", SRC, &[("A", UniformType::Float4)], &["Noise"]) else { return };
    let fade = ((k * 6.0).min(1.0)) * (1.0 - ((k - 0.95) / 0.75).clamp(0.0, 1.0));
    m.set_uniform("A", vec4(k.clamp(0.0, 1.0), time, seed.fract(), fade)); m.set_texture("Noise", n);
    gl_use_material(&m);
    draw_texture_ex(&t, c.x - 168.75, c.y - 280.0, WHITE, DrawTextureParams { dest_size: Some(vec2(337.5, 560.0)), rotation: turn, ..Default::default() });
    gl_use_default_material();
}
