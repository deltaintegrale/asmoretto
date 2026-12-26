// SPDX-License-Identifier: GPL-3.0-only
//! The 3D room: the game's models, textures and lights, drawn with a light toon-like shading.
use crate::gfx;
use crate::video::Video;
use macroquad::miniquad::*;
use macroquad::prelude::{vec2, vec3, vec4, Mat4, Vec2, Vec3, Vec4};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const LAMPS: usize = 8;
#[repr(C)]
#[derive(Clone, Copy)]
struct Uni { mvp: Mat4, model: Mat4, uvr: Vec4, tint: Vec4, p: Vec4, eye: Vec4, amb: Vec4, fog: Vec4, sun: Vec4, haze: Vec4, lp: [Vec4; LAMPS], ld: [Vec4; LAMPS], lc: [Vec4; LAMPS], lt: [Vec4; LAMPS], lr: [Vec4; LAMPS], refl: Vec4, clip: Vec4 }
/// Vertex data needed by the shadow and outline passes.
#[repr(C)]
#[derive(Clone, Copy)]
struct Low { mvp: Mat4, model: Mat4, uvr: Vec4, a: Vec4, b: Vec4, c: Vec4 }
/// Maximum distance stored by the shadow and outline passes, in units.
const FAR: f32 = 4000.0;
const VS: &str = "#version 100
precision highp float;
attribute vec3 pos; attribute vec3 nrm; attribute vec2 uv0;
uniform mat4 mvp; uniform mat4 model; uniform vec4 uvr; uniform vec4 haze;
varying highp vec3 wp; varying highp vec3 wn; varying highp vec2 uv;
void main(){ gl_Position = mvp * vec4(pos + nrm * haze.w, 1.0); wp = (model * vec4(pos, 1.0)).xyz; wn = mat3(model[0].xyz, model[1].xyz, model[2].xyz) * nrm; uv = uvr.xy + uv0 * uvr.zw; }";
/// Writes the distance from a light, or the normal and the depth from the camera.
const FS_LOW: &str = "#version 100
precision highp float;
varying highp vec3 wp; varying highp vec3 wn; varying highp vec2 uv;
uniform sampler2D tex; uniform vec4 a; uniform vec4 b;
void main(){
 if (b.y > 0.0 && texture2D(tex, uv).a < b.y) discard;
 float z = clamp((dot(wp, a.xyz) + a.w) / 4000.0, 0.0, 0.99999);
 if (b.x > 0.5) { vec3 n = normalize(wn) * 0.5 + 0.5; float h = floor(z * 255.0) / 255.0; gl_FragColor = vec4(n.x * 0.6 + n.z * 0.4, n.y * 0.6 + n.z * 0.4, h, (z - h) * 255.0); }
 else { vec4 e = fract(z * vec4(1.0, 255.0, 65025.0, 16581375.0)); gl_FragColor = e - e.yzww * vec4(1.0 / 255.0, 1.0 / 255.0, 1.0 / 255.0, 0.0); }
}";
/// Mask of a glowing object, where it is not hidden by something in front of it.
const FS_MASK: &str = "#version 100
precision highp float;
varying highp vec3 wp; varying highp vec3 wn; varying highp vec2 uv;
uniform sampler2D tex; uniform sampler2D edge; uniform vec4 a; uniform vec4 b; uniform vec4 c;
void main(){
 if (b.z > 0.0 && texture2D(tex, uv).a < b.z) discard;
 float z = dot(wp, a.xyz) + a.w; vec4 e = texture2D(edge, gl_FragCoord.xy * b.xy);
 if (z > (e.b + e.a / 255.0) * 4000.0 + 3.0 + z * 0.02) discard;
 gl_FragColor = vec4(c.rgb, 1.0);
}";
/// Compiled with N = number of lights, SOFT = soft shadow edges, CUT = alpha-tested or clipped by a mirror plane.
const FS: &str = "
precision highp float;
varying highp vec3 wp; varying highp vec3 wn; varying highp vec2 uv;
uniform sampler2D tex; uniform sampler2D sh; uniform sampler2D mir; uniform vec4 refl; uniform vec4 clip; uniform vec4 tint; uniform vec4 p; uniform vec4 eye; uniform vec4 amb; uniform vec4 fog; uniform vec4 sun; uniform vec4 haze;
uniform vec4 lp[8]; uniform vec4 ld[8]; uniform vec4 lc[8]; uniform vec4 lt[8]; uniform vec4 lr[8];
vec3 lin(vec3 c){ return c * (c * (c * 0.305306011 + 0.682171111) + 0.012522878); }
float far(vec2 q){ return dot(texture2D(sh, q), vec4(1.0, 1.0 / 255.0, 1.0 / 65025.0, 1.0 / 16581375.0)); }
/// Shadow factor of a light: 0 = blocked, 1 = lit.
float open(vec3 d, vec3 dir, vec4 t, float flat_){
 if (t.z <= 0.0) return 1.0;
 vec3 r = normalize(cross(dir, abs(dir.z) > 0.9 ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 0.0, 1.0)));
 vec3 u = cross(r, dir);
 float z = dot(d, dir);
 vec2 q = vec2(dot(d, r), dot(d, u)) / (t.w * (flat_ > 2.5 ? 1.0 : max(z, 0.1)));
 if (z < 1.0 || max(abs(q.x), abs(q.y)) > 0.99) return 1.0;
 float px = sun.w; vec2 c = t.xy + (q * 0.5 + 0.5) * t.z;
 float k = (z - 0.8 - z * 0.004) / 4000.0;
#ifndef SOFT
 return step(k, far(c));
#else
 vec2 f = fract(c / px - 0.5), g = (floor(c / px - 0.5) + 0.5) * px;
 float s0 = step(k, far(g)), s1 = step(k, far(g + vec2(px, 0.0))), s2 = step(k, far(g + vec2(0.0, px))), s3 = step(k, far(g + vec2(px, px)));
 return smoothstep(0.25, 0.75, mix(mix(s0, s1, f.x), mix(s2, s3, f.x), f.y));
#endif
}
vec3 film(vec3 x){ return clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0); }
void main(){
 vec4 c = texture2D(tex, uv);
#ifdef CUT
 if (p.y > 0.0 && c.a < p.y || dot(wp, clip.xyz) + clip.w < 0.0) discard;
#endif
 vec3 al = c.rgb * tint.rgb;
 float a = p.y > 0.0 ? 1.0 : c.a * tint.a;
 vec3 o = al;
 vec3 v = eye.xyz - wp; float far_ = length(v);
 if (p.x < 0.5) {
  vec3 n = normalize(wn); v /= far_; if (!gl_FrontFacing && p.w > 0.5) n = -n;
  vec3 e = amb.rgb;
  for (int i = 0; i < N; i++) {
   if (lc[i].w <= 0.0) continue;
   vec3 d = lp[i].xyz - wp; float q = dot(d, d) + 1.0; float w = 1.0;
   vec3 l = d / sqrt(q);
   if (lc[i].w > 2.5) l = -ld[i].xyz;
   else {
    float h = q * lr[i].x * lr[i].x;
    w = lr[i].y > 0.5 ? pow(clamp(1.0 - h, 0.0, 1.0), 8.0) : pow(clamp(1.0 - h * h, 0.0, 1.0), 2.0) * 10000.0 / q;
    if (lc[i].w < 1.5) { float s = clamp((dot(-l, ld[i].xyz) - ld[i].w) / max(lp[i].w - ld[i].w, 0.0001), 0.0, 1.0); w *= s * s; }
   }
   float t = dot(n, l);
   if (t <= 0.0 || w <= 0.0) continue;
   vec3 off = n * (0.6 + 0.003 * sqrt(q));
   e += lc[i].rgb * (w * t * open(wp + off - lp[i].xyz, ld[i].xyz, lt[i], lc[i].w));
  }
  // toon shading: darker side, highlights and rim light, all computed from one fixed direction
  float hl = dot(n, sun.xyz) * 0.5 + 0.5, rim = 1.0 - max(dot(n, v), 0.0), gl = dot(n, normalize(sun.xyz + v)) * 0.5 + 0.5;
  vec3 band = mix(vec3(0.4549, 0.4549, 0.498), vec3(1.0), smoothstep(0.40, 0.44, hl));
  band *= mix(vec3(1.0), vec3(1.55), smoothstep(0.9855, 0.9895, gl) * (hl > 0.42 ? 1.0 : 0.5));
  band *= mix(vec3(1.0), vec3(1.55), smoothstep(0.80, 0.84, rim) * smoothstep(0.55, 0.60, hl));
  o = lin(c.rgb) * tint.rgb * e * band * eye.w;
  float fz = max(wp.z - haze.x, 0.0) / haze.y;
  float f = (1.0 - exp(-far_ / fog.w)) * exp2(-fz);
  o = mix(o, fog.rgb, f);
  o = film(o); o = mix(o * 12.92, 1.055 * pow(o, vec3(0.41667)) - 0.055, step(0.0031308, o));
  // the polished floor shows a blurred reflection, stronger at a distance; the oval mirror shows a sharp one
  if (refl.z > 0.0) {
   vec2 s = gl_FragCoord.xy * refl.xy; vec3 m;
   if (refl.w > 0.5) m = texture2D(mir, s).rgb;
   else { vec2 r = refl.xy * (2.0 + 340.0 / far_); m = (texture2D(mir, s).rgb * 2.0 + texture2D(mir, s + r).rgb + texture2D(mir, s - r).rgb + texture2D(mir, s + vec2(r.x, -r.y)).rgb + texture2D(mir, s + vec2(-r.x, r.y)).rgb) / 6.0; }
   float w = refl.w > 0.5 ? 1.0 : mix(0.30, 0.95, pow(1.0 - max(dot(n, v), 0.0), 3.0)) * (0.55 + 0.45 * smoothstep(0.1, 0.5, c.g));
   o = 1.0 - (1.0 - o) * (1.0 - clamp(m * refl.z * w, 0.0, 1.0));
  }
 }
 if (p.x > 2.5) { vec2 q = fract(uv); float e = min(min(q.x, 1.0 - q.x), min(q.y, 1.0 - q.y)); float f = 1.0 - smoothstep(0.02, 0.12 + 0.22 * c.r, e); a = 1.0; o = mix(vec3(0.035, 0.045, 0.07), vec3(0.62, 0.74, 0.92), f * (0.45 + 0.55 * c.g)); }
 else if (p.x > 1.5) { a = tint.a * (0.35 + c.r) * (1.0 - smoothstep(0.05, 0.5, length(uv - 0.5))); o = tint.rgb; }
 o += al * p.z;
 gl_FragColor = vec4(o, a);
}";

pub struct Mat { pub name: String, pub base: String, pub tex: String, tint: [f32; 4], pub blend: u8, unlit: bool, two: bool }
pub enum Kind { Mesh(Vec<(usize, i32, i32)>, usize), Flip(String), Sprite(String), Cam(f32), Box(Vec3), None }
pub struct Item { pub level: usize, pub name: String, pub actor: String, pub class: String, pub m: Mat4, c: Vec3, r: f32, pub kind: Kind, pub hide: bool, pub tint: [f32; 4], pub lit: bool, cast: bool }
#[derive(Clone)]
struct Lamp { pos: Vec3, dir: Vec3, kind: u8, col: Vec3, inner: f32, outer: f32, actor: String, reach: f32, soft: bool, cast: bool, tile: Vec4 }
pub struct Level { pub name: String, pub on: bool, lamps: Vec<Lamp>, pub actors: Value }
#[derive(Clone, Copy, Debug)]
pub struct Cam { pub pos: Vec3, pub yaw: f32, pub pitch: f32, pub roll: f32, pub fov: f32 }
/// Transparent materials: depth test on, depth write off.
fn sheer() { unsafe { gl::glEnable(gl::GL_DEPTH_TEST); gl::glDepthFunc(gl::GL_LEQUAL); gl::glDepthMask(0); } }
/// Enables depth writes again (required for clearing).
fn solid() { unsafe { gl::glDepthMask(1); } }
impl Cam {
    pub fn axes(&self) -> (Vec3, Vec3, Vec3) {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        let f = vec3(cp * cy, cp * sy, sp);
        let r0 = vec3(-sy, cy, 0.0);
        let u0 = f.cross(r0);
        let (s, c) = self.roll.to_radians().sin_cos();
        (f, r0 * c - u0 * s, u0 * c + r0 * s)
    }
    /// The horizontal field of view is defined for 16:9; wider screens show more at the sides.
    fn proj(&self, aspect: f32) -> Mat4 {
        let t = (self.fov.to_radians() / 2.0).tan() * 9.0 / 16.0;
        let t = if aspect < 16.0 / 9.0 { t * (16.0 / 9.0) / aspect } else { t };
        Mat4::perspective_rh_gl(2.0 * t.atan(), aspect, 2.0, 6000.0)
    }
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let (f, r, u) = self.axes();
        let p = self.pos;
        let v = Mat4::from_cols(vec4(r.x, u.x, -f.x, 0.0), vec4(r.y, u.y, -f.y, 0.0), vec4(r.z, u.z, -f.z, 0.0), vec4(-r.dot(p), -u.dot(p), f.dot(p), 1.0));
        self.proj(aspect) * v
    }
    /// Tangents of the horizontal and vertical half angles.
    pub fn open(&self, aspect: f32) -> Vec2 { let t = (self.fov.to_radians() / 2.0).tan() * 9.0 / 16.0; let t = if aspect < 16.0 / 9.0 { t * (16.0 / 9.0) / aspect } else { t }; vec2(t * aspect, t) }
    /// Homography from this camera's image (-1..1) to the image of `o`; both cameras share the same position.
    pub fn onto(&self, o: &Cam, aspect: f32) -> [Vec4; 3] {
        let ((f, r, u), (f1, r1, u1), a, b) = (self.axes(), o.axes(), self.open(aspect), o.open(aspect));
        let row = |v: Vec3, k: f32| vec4(r.dot(v) * a.x * k, u.dot(v) * a.y * k, f.dot(v) * k, 0.0);
        [row(r1, 1.0 / b.x), row(u1, 1.0 / b.y), row(f1, 1.0)]
    }
    /// Screen position (0..1) of a point, None when it is behind the camera.
    pub fn project(&self, p: Vec3, aspect: f32) -> Option<Vec2> { let q = self.view_proj(aspect) * vec4(p.x, p.y, p.z, 1.0); (q.w > 1.0).then(|| vec2(q.x / q.w * 0.5 + 0.5, 0.5 - q.y / q.w * 0.5)) }
}
/// An object placed by the game code: bottles, glasses, key items.
#[derive(Clone)]
pub struct Extra { pub m: Mat4, pub what: What, pub tint: [f32; 4], pub order: f32 }
#[derive(Clone)]
pub enum What { Tex(String), Flip(String, usize), Film(Rc<RefCell<Video>>, bool), Own(TextureId), Mesh(usize, Option<usize>) }

fn tune(i: usize, d: f32) -> f32 { std::env::var("ASMO_LAMPS").ok().and_then(|v| v.split(',').nth(i).and_then(|x| x.parse().ok())).unwrap_or(d) }
/// Bounce light from the lit floor and counter onto the walls: (position, intensity in candela). Estimated; the game computes it at run time.
fn bounce(level: &str) -> Vec<(Vec3, f32)> {
    if level.contains("Light_Search") { vec![(vec3(0.0, -40.0, 40.0), 220.0), (vec3(-250.0, -60.0, 160.0), 80.0), (vec3(0.0, -330.0, 140.0), 120.0)] }
    else if level.contains("Light_MainGame") { vec![(vec3(0.0, -150.0, 160.0), 60.0), (vec3(0.0, 0.0, 120.0), 60.0)] }
    else { vec![] }
}
/// Weight of each light, tuned by comparing with images of the game.
fn weigh(level: &str, lamp: &str) -> f32 {
    if level.contains("Light_Search") { match lamp { "SpotLight_0" => tune(0, 0.7), "SpotLight_3" => tune(1, 1.2), "SpotLight_4" => tune(2, 1.0), "SpotLight_5" => tune(3, 2.5), "SpotLight_6" | "SpotLight_9" => tune(4, 0.25), _ => 1.0 } }
    else if level.contains("Light_MainGame") { match lamp { "SpotLight_6" => tune(5, 0.04), "SpotLight_0" | "SpotLight_4" => tune(6, 0.5), "SpotLight_3" => tune(7, 1.0), _ => 1.0 } }
    else { 1.0 }
}
/// What a render pass draws: everything, only opaque objects, or only transparent and moving ones.
#[derive(Clone, Copy, PartialEq)]
pub enum Take { All, Solid, Rest }
/// Cached colour and depth of the opaque part of the room for one camera position; the rest is drawn over it.
struct Still { color: TextureId, solid: RenderPass, live: RenderPass, size: (u32, u32), on: TextureId, key: u64 }
/// The walkable floor, seen from above.
pub struct Floor { x: f32, y: f32, w: usize, h: usize, full: Vec<bool>, pub z: f32 }
const CELL: f32 = 8.0;
impl Floor {
    fn new(x: f32, y: f32, x1: f32, y1: f32, z: f32) -> Floor { let (w, h) = (((x1 - x) / CELL) as usize, ((y1 - y) / CELL) as usize); Floor { x, y, w, h, full: vec![false; w * h], z } }
    fn cell(&self, p: Vec3) -> Option<usize> { let (i, j) = ((p.x - self.x) / CELL, (p.y - self.y) / CELL); (i >= 0.0 && j >= 0.0 && (i as usize) < self.w && (j as usize) < self.h).then(|| j as usize * self.w + i as usize) }
    fn stamp(&mut self, a: Vec3, b: Vec3, c: Vec3) {
        let (lo, hi) = (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z));
        if hi < self.z + 32.0 || lo > self.z + 150.0 { return }
        let n = (((b - a).length().max((c - a).length()).max((c - b).length()) / 6.0) as usize + 1).min(220);
        for i in 0..=n { for j in 0..=(n - i) { let p = a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32); if p.z > self.z + 32.0 && p.z < self.z + 150.0 { if let Some(k) = self.cell(p) { self.full[k] = true } } } }
    }
    /// True when a person of this width would collide at this position.
    pub fn blocked(&self, p: Vec3, r: f32) -> bool {
        for k in 0..12 { let a = k as f32 * std::f32::consts::TAU / 12.0; if self.cell(p + vec3(a.cos() * r, a.sin() * r, 0.0)).map(|c| self.full[c]).unwrap_or(true) { return true } }
        self.cell(p).map(|c| self.full[c]).unwrap_or(true)
    }
}
pub struct Room {
    pub levels: Vec<Level>, pub items: Vec<Item>, pub mats: Vec<Mat>, pub meshes: Vec<(String, Vec<(usize, i32, i32)>, i32, f32, Vec3)>, pub extra: Vec<Extra>, pub over: HashMap<String, (bool, Mat4)>,
    /// quality (0 low, 1 medium, 2 high); whether lights cast shadows; glowing objects and their colours
    pub grade: usize, pub cast: bool, pub hot: Vec<(usize, [f32; 3])>, pub mir: [Option<macroquad::prelude::RenderTarget>; 2], pub mir_on: [bool; 2], glass: Option<usize>,
    shapes: [Option<[[Pipeline; 6]; 2]>; 3], mask: Pipeline, vb: BufferId, ib: BufferId, quad: Bindings, film: Pipeline, low: [Pipeline; 3], dark: Option<macroquad::prelude::RenderTarget>, dark_key: u64, pub sun: Vec3, pub haze: Vec2, white: TextureId, tex: Vec<Option<TextureId>>, texq: Vec<usize>, pub gain: f32, pub amb: Vec3, pub fog: Vec4, sprites: Value, flips: Value, pub time: f32, pub drawn: usize, pub skip: Vec<String>, pub blank: Vec<&'static str>, pub fam: Option<Rc<RefCell<Video>>>, pub fam_tint: Vec3, pub floors: Vec<Floor>,
    /// for every item: visible or not, transform and centre
    st: Vec<(bool, Mat4, Vec3)>, still: Option<Still>, copy: Pipeline, key: u64, was: u64, edge_key: u64, picks: RefCell<(u64, Vec<Option<(Vec3, [[Vec4; LAMPS]; 5])>>)>, dark_at: (u64, f64),
}
fn f(v: &Value) -> f32 { v.as_f64().unwrap_or(0.0) as f32 }
pub fn mat(v: &Value) -> Mat4 { let g = |i: usize| f(&v[i]); Mat4::from_cols(vec4(g(0), g(1), g(2), 0.0), vec4(g(3), g(4), g(5), 0.0), vec4(g(6), g(7), g(8), 0.0), vec4(g(9), g(10), g(11), 1.0)) }
fn attrs() -> [VertexAttribute; 3] { [VertexAttribute::new("pos", VertexFormat::Float3), VertexAttribute::new("nrm", VertexFormat::Float3), VertexAttribute::new("uv0", VertexFormat::Float2)] }
fn uniforms() -> Vec<UniformDesc> {
    let u = |n: &str, t| UniformDesc::new(n, t);
    vec![u("mvp", UniformType::Mat4), u("model", UniformType::Mat4), u("uvr", UniformType::Float4), u("tint", UniformType::Float4), u("p", UniformType::Float4), u("eye", UniformType::Float4), u("amb", UniformType::Float4), u("fog", UniformType::Float4), u("sun", UniformType::Float4), u("haze", UniformType::Float4),
        u("lp", UniformType::Float4).array(LAMPS), u("ld", UniformType::Float4).array(LAMPS), u("lc", UniformType::Float4).array(LAMPS), u("lt", UniformType::Float4).array(LAMPS), u("lr", UniformType::Float4).array(LAMPS), u("refl", UniformType::Float4), u("clip", UniformType::Float4)]
}
fn pipe(s: ShaderId, cull: CullFace, blend: u8) -> Pipeline {
    ctx().new_pipeline(&[BufferLayout::default()], &attrs(), s, PipelineParams {
        color_write: (true, true, true, blend == 3), cull_face: cull, front_face_order: FrontFaceOrder::CounterClockwise, depth_test: Comparison::LessOrEqual, depth_write: blend == 0,
        color_blend: match blend { 0 => None, 1 | 3 => Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), _ => Some(BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::One)) },
        alpha_blend: (blend > 0).then(|| BlendState::new(Equation::Add, BlendFactor::One, BlendFactor::OneMinusValue(BlendValue::SourceAlpha))), ..Default::default() })
}
/// Compiles the room's shaders for one quality level: opaque ones (they allow early depth tests) and alpha-tested ones.
fn shapes(grade: usize) -> [[Pipeline; 6]; 2] {
    std::array::from_fn(|cut| {
        let head = format!("#version 100\n#define N {}\n{}{}", [4, 5, 8][grade], if grade > 0 { "#define SOFT\n" } else { "" }, if cut == 1 { "#define CUT\n" } else { "" });
        let sh = ctx().new_shader(ShaderSource::Glsl { vertex: VS, fragment: &(head + FS) }, ShaderMeta { images: vec!["tex".into(), "sh".into(), "mir".into()], uniforms: UniformBlockLayout { uniforms: uniforms() } }).unwrap_or_else(|e| panic!("room shader {e:?}"));
        [pipe(sh, CullFace::Back, 0), pipe(sh, CullFace::Nothing, 0), pipe(sh, CullFace::Nothing, 1), pipe(sh, CullFace::Nothing, 2), pipe(sh, CullFace::Front, 0), pipe(sh, CullFace::Nothing, 3)]
    })
}
fn ctx() -> &'static mut dyn RenderingBackend { unsafe { macroquad::window::get_internal_gl().quad_context } }

impl Room {
    pub fn new(db: &Value) -> Room {
        let j = crate::fs::json("room.json");
        let bin = crate::fs::read("room.bin").unwrap_or_default();
        let c = ctx();
        let mut meshes = vec![];
        let (mut vlo, mut iall) = (vec![], Vec::<u32>::new());
        for m in j["meshes"].as_array().into_iter().flatten() {
            let (vo, vn, io) = (m["vo"].as_u64().unwrap() as usize, m["vn"].as_u64().unwrap() as usize, m["io"].as_u64().unwrap() as usize);
            let base = (vlo.len() / 32) as u32;
            let vs = &bin[vo..vo + vn * 32];
            vlo.extend_from_slice(vs);
            let (mut lo, mut hi) = (Vec3::splat(1e9), Vec3::splat(-1e9));
            for v in vs.chunks_exact(32) { let g = |o: usize| f32::from_le_bytes(v[o..o + 4].try_into().unwrap()); let p = vec3(g(0), g(4), g(8)); lo = lo.min(p); hi = hi.max(p) }
            let start = iall.len();
            let mut parts = vec![];
            for p in m["parts"].as_array().into_iter().flatten() {
                let (first, tris) = (p[1].as_u64().unwrap() as usize, p[2].as_u64().unwrap() as usize);
                parts.push((p[0].as_i64().filter(|v| *v >= 0).map(|v| v as usize).unwrap_or(usize::MAX), iall.len() as i32, tris as i32 * 3));
                iall.extend(bin[io + first * 4..io + (first + tris * 3) * 4].chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) + base));
            }
            meshes.push((m["name"].as_str().unwrap_or("").to_string(), parts, start as i32, (hi - lo).length() / 2.0, (hi + lo) / 2.0));
        }
        let vb = c.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&vlo.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect::<Vec<f32>>()));
        let ib = c.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&iall));
        let q: [f32; 32] = [0., 0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 0., 1., 0., 1., 1., 1., 0., 1., 0., 1., 0., 1., 0., 0., 0., 1., 0., 1., 0., 0., 0.];
        let white = c.new_texture_from_rgba8(1, 1, &[255; 4]);
        let qb = c.new_buffer(BufferType::VertexBuffer, BufferUsage::Immutable, BufferSource::slice(&q));
        let qi = c.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u32, 1, 2, 0, 2, 3]));
        let quad = Bindings { vertex_buffers: vec![qb], index_buffer: qi, images: vec![white] };
        let u = |n: &str, t| UniformDesc::new(n, t);
        let vfs = format!("#version 100\nprecision highp float; varying highp vec3 wp; varying highp vec3 wn; varying highp vec2 uv; uniform sampler2D TexY; uniform sampler2D TexU; uniform sampler2D TexV; uniform vec4 tint; uniform vec4 p;\n{}\nvoid main(){{ vec4 c = vec4(yuv(uv), 1.0); if (p.x > 0.5) c = key(c.rgb); if (c.a < 0.02) discard; gl_FragColor = vec4(c.rgb * tint.rgb, c.a * tint.a); }}", gfx::YUV);
        let vsh = c.new_shader(ShaderSource::Glsl { vertex: VS, fragment: &vfs }, ShaderMeta { images: vec!["TexY".into(), "TexU".into(), "TexV".into()], uniforms: UniformBlockLayout { uniforms: uniforms() } }).unwrap_or_else(|e| panic!("film shader {e:?}"));
        let attrs = attrs();
        let film = pipe(vsh, CullFace::Nothing, 3);
        let c = ctx();
        let lu = vec![u("mvp", UniformType::Mat4), u("model", UniformType::Mat4), u("uvr", UniformType::Float4), u("a", UniformType::Float4), u("b", UniformType::Float4), u("c", UniformType::Float4)];
        let lsh = c.new_shader(ShaderSource::Glsl { vertex: VS, fragment: FS_LOW }, ShaderMeta { images: vec!["tex".into()], uniforms: UniformBlockLayout { uniforms: lu.clone() } }).unwrap_or_else(|e| panic!("shadow shader {e:?}"));
        let msh = c.new_shader(ShaderSource::Glsl { vertex: VS, fragment: FS_MASK }, ShaderMeta { images: vec!["tex".into(), "edge".into()], uniforms: UniformBlockLayout { uniforms: lu } }).unwrap_or_else(|e| panic!("mask shader {e:?}"));
        let mask = c.new_pipeline(&[BufferLayout::default()], &attrs, msh, PipelineParams { cull_face: CullFace::Nothing, front_face_order: FrontFaceOrder::CounterClockwise, depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() });
        let mut plain = |cull: CullFace| c.new_pipeline(&[BufferLayout::default()], &attrs, lsh, PipelineParams { cull_face: cull, front_face_order: FrontFaceOrder::CounterClockwise, depth_test: Comparison::LessOrEqual, depth_write: true, ..Default::default() });
        let low = [plain(CullFace::Nothing), plain(CullFace::Front), plain(CullFace::Back)];
        let mats: Vec<Mat> = j["mats"].as_array().into_iter().flatten().map(|m| {
            let s = |k: &str| m[k].as_str().unwrap_or("").to_string();
            let b = s("blend");
            Mat { name: s("name"), base: s("base"), tex: s("tex"), tint: std::array::from_fn(|i| m["tint"][i].as_f64().unwrap_or(1.0) as f32), blend: if b == "Masked" { 1 } else if b.contains("Additive") { 3 } else if b.contains("Trans") { 2 } else { 0 }, unlit: m["unlit"] == true, two: m["two"] == true }
        }).collect();
        let csh = c.new_shader(ShaderSource::Glsl { vertex: VS, fragment: "#version 100\nprecision highp float; varying highp vec3 wp; varying highp vec3 wn; varying highp vec2 uv; uniform sampler2D tex; void main(){ gl_FragColor = texture2D(tex, uv); }" }, ShaderMeta { images: vec!["tex".into()], uniforms: UniformBlockLayout { uniforms: vec![u("mvp", UniformType::Mat4), u("model", UniformType::Mat4), u("uvr", UniformType::Float4), u("a", UniformType::Float4), u("b", UniformType::Float4), u("c", UniformType::Float4)] } }).unwrap_or_else(|e| panic!("copy shader {e:?}"));
        let copy = c.new_pipeline(&[BufferLayout::default()], &attrs, csh, PipelineParams { cull_face: CullFace::Nothing, depth_test: Comparison::Always, depth_write: false, ..Default::default() });
        let (mut levels, mut items) = (vec![], vec![]);
        for (li, (n, l)) in j["levels"].as_object().into_iter().flatten().enumerate() {
            let mut lamps: Vec<Lamp> = l["lights"].as_array().into_iter().flatten().filter_map(|x| {
                let (p, m) = (&x["p"], mat(&x["m"]));
                let kind = match x["k"].as_str()? { "Spot" => 0, "Poin" => 1, "Dire" => 2, _ => return None };
                let c = &p["LightColor"];
                let g = |k: &str| (c[k].as_f64().unwrap_or(255.0) as f32 / 255.0).powf(2.2);
                let i = p["Intensity"].as_f64().unwrap_or(if kind == 2 { 3.0 } else { 5000.0 }) as f32;
                // a spotlight without a stored rotation points straight down
                let dir = m.x_axis.truncate().normalize(); let dir = if kind == 0 && (dir - Vec3::X).length() < 0.001 && (m.y_axis.truncate().normalize() - Vec3::Y).length() < 0.001 { Vec3::NEG_Z } else { dir };
                let i = i * weigh(n, x["a"].as_str().unwrap_or(""));
                let cd = if kind == 2 { 1.0 } else if p["IntensityUnits"] == "Candelas" { 1.0 } else { 16.0 / 10000.0 };
                let outer = p["OuterConeAngle"].as_f64().unwrap_or(44.0) as f32;
                Some(Lamp { reach: 1.0 / p["AttenuationRadius"].as_f64().unwrap_or(1000.0) as f32, soft: p["bUseInverseSquaredFalloff"] == false, cast: p["CastShadows"] != false && kind != 1, tile: Vec4::ZERO, pos: m.w_axis.truncate(), dir, kind, col: vec3(g("R"), g("G"), g("B")) * i * if p["bUseInverseSquaredFalloff"] == false { 1.0 } else { cd }, inner: (p["InnerConeAngle"].as_f64().unwrap_or(0.0) as f32).min(outer - 1.0).to_radians().cos(), outer: outer.min(89.0).to_radians().cos(), actor: x["a"].as_str().unwrap_or("").into() })
            }).collect();
            for (p, i) in &bounce(n) { lamps.push(Lamp { reach: 1.0 / 1500.0, soft: false, cast: false, tile: Vec4::ZERO, pos: *p, dir: Vec3::NEG_Z, kind: 1, col: vec3(1.0, 0.72, 0.84) * *i * tune(8, 0.03), inner: 1.0, outer: 0.0, actor: String::new() }) }
            for x in l["items"].as_array().into_iter().flatten() {
                let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
                let m = mat(&x["m"]);
                let kind = if let Some(i) = x["mesh"].as_u64() {
                    let parts = meshes[i as usize].1.iter().enumerate().map(|(k, p)| (x["mats"][k].as_i64().filter(|v| *v >= 0).map(|v| v as usize).unwrap_or(p.0), p.1, p.2)).collect();
                    Kind::Mesh(parts, i as usize)
                } else if x.get("flip").is_some() { Kind::Flip(s("flip")) } else if x.get("sprite").is_some() { Kind::Sprite(s("sprite")) } else if x.get("cam").is_some() { Kind::Cam(f(&x["cam"])) }
                else if x["box"].is_object() { Kind::Box(vec3(f(&x["box"]["X"]), f(&x["box"]["Y"]), f(&x["box"]["Z"]))) } else { Kind::None };
                let (c0, r0) = if let Kind::Mesh(_, i) = &kind { (meshes[*i].4, meshes[*i].3) } else { (Vec3::ZERO, 900.0) };
                let k = m.x_axis.truncate().length().max(m.y_axis.truncate().length()).max(m.z_axis.truncate().length());
                items.push(Item { level: li, name: s("n"), actor: s("a"), class: s("c"), c: m.transform_point3(c0), r: r0 * k, m, kind, hide: x["hide"].as_i64() == Some(1), tint: std::array::from_fn(|i| x["tint"][i].as_f64().unwrap_or(1.0) as f32), lit: false, cast: x["ns"].as_i64() != Some(1) });
            }
            levels.push(Level { name: n.clone(), on: false, lamps, actors: l["actors"].clone() });
        }
        let mut floors = vec![Floor::new(-900.0, -620.0, 900.0, 460.0, 0.0), Floor::new(-1700.0, -900.0, -1100.0, -300.0, -594.0)];
        for i in &items {
            let n: &String = &levels[i.level].name;
            if n.contains("Opening") || n.contains("Fam") || n.contains("Light") || i.hide || i.class.contains("Interact") || i.class.contains("BT0000") || i.class.contains("Board") { continue }
            if let Kind::Mesh(parts, _) = &i.kind { for p in parts {
                let at = |k: usize| { let v = iall[k] as usize * 32; let g = |o: usize| f32::from_le_bytes(vlo[v + o..v + o + 4].try_into().unwrap()); i.m.transform_point3(vec3(g(0), g(4), g(8))) };
                for t in 0..(p.2 / 3) as usize { let k = p.1 as usize + t * 3; let (a, b, c) = (at(k), at(k + 1), at(k + 2)); for f in &mut floors { f.stamp(a, b, c) } }
            } }
        }
        let n = mats.len();
        let (mut sprites, mut flips) = (Value::Null, Value::Null);
        if db.is_object() { sprites = db["sprites"].clone(); flips = db["flips"].clone() }
        let mut texq: Vec<usize> = vec![];
        for i in &items { if let Kind::Mesh(p, _) = &i.kind { for q in p { if q.0 != usize::MAX && !texq.contains(&q.0) { texq.push(q.0) } } } }
        let glass = items.iter().position(|i| matches!(&i.kind, Kind::Mesh(p, _) if p.iter().any(|q| mats.get(q.0).is_some_and(|m: &Mat| m.name == "MI_Mirror"))));
        Room { grade: 2, blank: vec![], cast: true, hot: vec![], mir: [None, None], mir_on: [false; 2], glass, shapes: [None, None, None], mask, levels, items, mats, meshes, extra: vec![], over: HashMap::new(), vb, ib, quad, film, low, dark: None, dark_key: 0, sun: vec3(-0.6, 0.59, 0.55).normalize(), haze: vec2(0.0, 54.93), white, tex: vec![None; n], texq, gain: 0.05, amb: vec3(0.35, 0.3, 0.38), fog: vec4(0.0645, 0.0567, 0.062, 830.0), sprites, flips, st: vec![], still: None, copy, key: 0, was: 0, edge_key: 0, picks: RefCell::new((0, vec![])), dark_at: (0, 0.0), time: 0.0, drawn: 0, skip: vec![], fam: None, fam_tint: Vec3::ONE, floors }
    }
    /// Loads all room textures on worker threads; call until it returns 1.
    pub fn load(&mut self) -> f32 {
        type J = (Vec<usize>, Option<gfx::Raw>);
        thread_local! { static RX: RefCell<Option<(std::sync::mpsc::Receiver<J>, usize, usize)>> = const { RefCell::new(None) }; }
        RX.with(|r| {
            let mut r = r.borrow_mut();
            if r.is_none() {
                let (tx, rx) = std::sync::mpsc::channel();
                let mut by: HashMap<String, Vec<usize>> = HashMap::new();
                for i in &self.texq { let t = &self.mats[*i].tex; if !t.is_empty() { by.entry(t.clone()).or_default().push(*i) } }
                let n = by.len();
                for (name, ids) in by { let tx = tx.clone(); gfx::pool(Box::new(move || {
                    let mut r = gfx::load_raw(&name);
                    let cap = if cfg!(target_os = "android") { 1024 } else { 2048 };
                    while let Some(x) = r.as_ref().filter(|x| x.w.max(x.h) > cap) { r = Some(x.half()) }
                    let _ = tx.send((ids, r));
                })) }
                *r = Some((rx, 0, n));
            }
            let (rx, done, n) = r.as_mut().unwrap();
            while let Ok((ids, x)) = rx.try_recv() {
                *done += 1;
                if let Some(x) = x {
                    let c = ctx();
                    let t = c.new_texture_from_data_and_format(&x.px, TextureParams { width: x.w as u32, height: x.h as u32, format: TextureFormat::RGBA8, wrap: TextureWrap::Repeat, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, mipmap_filter: MipmapFilterMode::Linear, allocate_mipmaps: true, ..Default::default() });
                    c.texture_generate_mipmaps(t);
                    c.texture_set_min_filter(t, FilterMode::Linear, MipmapFilterMode::Linear);
                    for i in ids { self.tex[i] = Some(t) }
                }
            }
            if *n == 0 { 1.0 } else { *done as f32 / *n as f32 }
        })
    }
    pub fn level(&mut self, name: &str, on: bool) { if let Some(l) = self.levels.iter_mut().find(|l| l.name == name || l.name.ends_with(&format!("MainGame_{name}"))) { l.on = on } }
    /// Hash of the currently enabled levels.
    pub fn level_key(&self) -> u64 { self.levels.iter().fold(1, |a, l| a << 1 | l.on as u64) }
    pub fn mesh(&self, name: &str) -> usize { self.meshes.iter().position(|m| m.0 == name).unwrap_or(0) }
    pub fn material(&self, name: &str) -> Option<usize> { self.mats.iter().position(|m| m.name == name) }
    pub fn frame_of(&self, flip: &str, t: f32, looped: bool) -> usize { let (n, fps) = self.flip_len(flip); if n == 0 { return 0 } let k = (t * fps) as usize; if looped { k % n } else { k.min(n - 1) } }
    pub fn flip_len(&self, flip: &str) -> (usize, f32) { let v = &self.flips[flip]; (v["frames"].as_array().map(|a| a.iter().map(|q| q[1].as_u64().unwrap_or(1) as usize).sum()).unwrap_or(0), v["fps"].as_f64().unwrap_or(24.0) as f32) }
    pub fn flip_sprite(&self, flip: &str, frame: usize) -> String { let mut k = frame; for q in self.flips[flip]["frames"].as_array().into_iter().flatten() { let r = q[1].as_u64().unwrap_or(1) as usize; if k < r { return q[0].as_str().unwrap_or("").into() } k -= r } String::new() }
    /// Common bounds of all frames of a flipbook (left, top, right, bottom), in units.
    pub fn flip_box(&self, flip: &str) -> [f32; 4] {
        thread_local! { static B: RefCell<HashMap<String, [f32; 4]>> = RefCell::new(HashMap::new()); }
        if let Some(b) = B.with(|b| b.borrow().get(flip).copied()) { return b }
        let mut o = [1e9f32, -1e9, -1e9, 1e9];
        for q in self.flips[flip]["frames"].as_array().into_iter().flatten() { if let Some((_, r, _)) = self.sprite(q[0].as_str().unwrap_or("")) { o = [o[0].min(r[0]), o[1].max(r[1]), o[2].max(r[2]), o[3].min(r[3])] } }
        if o[0] > o[2] { o = [-0.5, 0.5, 0.5, -0.5] }
        B.with(|b| b.borrow_mut().insert(flip.into(), o));
        o
    }
    /// Size of a flipbook's sheet, in units.
    pub fn flip_sheet(&self, flip: &str) -> (f32, f32) {
        let mut o = (0.0f32, 1920.0f32, 1080.0f32);
        for q in self.flips[flip]["frames"].as_array().into_iter().flatten() { if let Some((_, r, u)) = self.sprite(q[0].as_str().unwrap_or("")) { let a = (u[2] - u[0]) * (u[3] - u[1]); if a > o.0 { o = (a, (r[2] - r[0]) / (u[2] - u[0]), (r[1] - r[3]) / (u[3] - u[1])) } } }
        (o.1.max(1.0), o.2.max(1.0))
    }
    /// (texture, rectangle in units, rectangle inside the texture)
    pub fn sprite(&self, name: &str) -> Option<(String, [f32; 4], [f32; 4])> { let a = self.sprites[name].as_array()?; let g = |i: usize| f(&a[i]); Some((a[0].as_str()?.into(), [g(1), g(2), g(3), g(4)], [g(5), g(6), g(7), g(8)])) }

    /// The room object closest to a hiding place.
    pub fn hiding(&self, at: Vec3) -> Option<usize> {
        let mut b = (90.0f32, None);
        for (i, it) in self.items.iter().enumerate() { if it.class == "StaticMeshActor" && matches!(it.kind, Kind::Mesh(..)) && !it.hide && self.levels[it.level].name.contains("InteractObject") { let d = (it.c - at).length(); if d < b.0 { b = (d, Some(i)) } } }
        b.1
    }
    fn lamps(&self, at: Vec3, r: f32, u: &mut Uni) {
        let mut v: Vec<(f32, &Lamp)> = vec![];
        for l in self.levels.iter().filter(|l| l.on) { for a in &l.lamps {
            if self.over.get(&a.actor).is_some_and(|o| o.0) { continue }
            let d = (a.pos - at).length();
            if a.kind != 2 && (d - r) * a.reach > 1.0 { continue }
            let s = if a.kind == 2 { a.col.max_element() } else if a.soft { a.col.max_element() } else { a.col.max_element() * 10000.0 / (d - r).max(30.0).powi(2) };
            if a.kind == 0 && d > r + 5.0 { let half = (r / d).clamp(0.0, 1.0).asin(); if (at - a.pos).normalize().dot(a.dir).clamp(-1.0, 1.0).acos() > a.outer.acos() + half + 0.05 { continue } }
            if s > 0.002 { v.push((s, a)) }
        } }
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        for i in 0..LAMPS {
            if let Some((_, a)) = v.get(i) {
                u.lp[i] = a.pos.extend(a.inner.max(a.outer + 0.0001));
                u.ld[i] = a.dir.extend(a.outer);
                u.lc[i] = (a.col / std::f32::consts::PI).extend(match a.kind { 0 => 1.0, 1 => 2.0, _ => 3.0 });
                u.lt[i] = a.tile;
                u.lr[i] = vec4(a.reach, if a.soft { 1.0 } else { 0.0 }, 0.0, 0.0);
                if a.kind == 2 { u.lp[i] = Self::sun_eye(a.dir).extend(1.0) }
            } else { u.lc[i] = Vec4::ZERO }
        }
    }
    /// The lights affecting item `i`, updated only when lights or shadows changed or the item moved.
    fn lamps_of(&self, i: usize, u: &mut Uni) {
        let (at, r) = (self.st[i].2, self.items[i].r);
        let mut p = self.picks.borrow_mut();
        if p.0 != self.dark_key || p.1.len() != self.items.len() { p.0 = self.dark_key; p.1.clear(); p.1.resize(self.items.len(), None) }
        if let Some((c, l)) = &p.1[i] { if *c == at { [u.lp, u.ld, u.lc, u.lt, u.lr] = *l; return } }
        self.lamps(at, r, u);
        p.1[i] = Some((at, [u.lp, u.ld, u.lc, u.lt, u.lr]));
    }
    /// Updates the visible items and their transforms, once per frame.
    pub fn settle(&mut self) {
        let mut st = std::mem::take(&mut self.st);
        st.clear();
        st.extend(self.items.iter().map(|it| {
            if !self.levels[it.level].on || it.hide || self.skip.contains(&it.name) { return (false, it.m, it.c) }
            match self.over.get(&it.actor).or(self.over.get(&it.name)) { Some(o) => (!o.0, o.1 * it.m, o.1.transform_point3(it.c)), None => (true, it.m, it.c) }
        }));
        self.st = st;
    }
    /// Hash of everything that affects the opaque part of the image.
    fn sight(&self, cam: &Cam, px: Vec2) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        let mut add = |v: u32| { h = (h ^ v as u64).wrapping_mul(0x100000001b3).rotate_left(5) };
        for v in [cam.pos.x, cam.pos.y, cam.pos.z, cam.yaw, cam.pitch, cam.roll, cam.fov, px.x, px.y, self.gain, self.amb.x, self.amb.y, self.amb.z, self.haze.x, self.haze.y, self.fog.x, self.fog.y, self.fog.z, self.fog.w] { add(v.to_bits()) }
        add(self.grade as u32); add(self.cast as u32); add(self.dark_key as u32); add((self.dark_key >> 32) as u32);
        for b in &self.blank { for c in b.bytes() { add(c as u32) } }
        for (s, it) in self.st.iter().zip(&self.items) { if !matches!(it.kind, Kind::Mesh(..)) { continue } add(s.0 as u32 | (it.lit as u32) << 1); if s.0 { for v in s.1.to_cols_array() { add(v.to_bits()) } } }
        h | 1
    }
    /// Renders the room into `to`. While the camera is still, the opaque objects are reused from a cached image and only transparent and moving ones are drawn again.
    pub fn picture(&mut self, cam: &Cam, aspect: f32, to: TextureId, pass: RenderPass, px: Vec2, keep: bool) {
        const DEEP: PassAction = PassAction::Clear { color: Some((0.004, 0.003, 0.006, 0.0)), depth: Some(1.0), stencil: None };
        let same = self.key == self.was;
        self.was = self.key;
        let have = self.still.as_ref().is_some_and(|s| s.key == self.key && s.on == to && s.size == (px.x as u32, px.y as u32));
        if !keep || !have && !same || self.mir_on[0] || self.mir_on[1] {
            ctx().begin_pass(Some(pass), DEEP);
            self.draw(cam, aspect, None, px, Take::All);
            ctx().end_render_pass();
            return
        }
        if !have {
            let size = (px.x as u32, px.y as u32);
            if self.still.as_ref().is_none_or(|s| s.size != size || s.on != to) {
                let c = ctx();
                // the depth buffer is shared and deleted with the first pass; the colour texture has another owner, so only the framebuffer is deleted here
                if let Some(s) = self.still.take() { c.delete_render_pass(s.solid) }
                let p = |f| TextureParams { width: size.0, height: size.1, format: f, wrap: TextureWrap::Clamp, min_filter: FilterMode::Nearest, mag_filter: FilterMode::Nearest, ..Default::default() };
                let color = c.new_render_texture(p(TextureFormat::RGBA8));
                let depth = c.new_render_texture(p(TextureFormat::Depth));
                let solid = c.new_render_pass(color, Some(depth));
                let live = c.new_render_pass(to, Some(depth));
                self.still = Some(Still { color, solid, live, size, on: to, key: 0 });
            }
            let k = self.still.as_ref().unwrap().solid;
            ctx().begin_pass(Some(k), DEEP);
            self.draw(cam, aspect, None, px, Take::Solid);
            ctx().end_render_pass();
            self.still.as_mut().unwrap().key = self.key;
        }
        let (live, color) = { let s = self.still.as_ref().unwrap(); (s.live, s.color) };
        let c = ctx();
        c.begin_pass(Some(live), PassAction::Clear { color: Some((0.0, 0.0, 0.0, 0.0)), depth: None, stencil: None });
        self.quad.images = vec![color];
        c.apply_pipeline(&self.copy);
        c.apply_bindings(&self.quad);
        let m = Mat4::from_cols(vec4(2.0, 0.0, 0.0, 0.0), vec4(0.0, 0.0, 1.0, 0.0), vec4(0.0, 2.0, 0.0, 0.0), vec4(-1.0, -1.0, 0.0, 1.0));
        c.apply_uniforms(UniformsSource::table(&Low { mvp: m, model: m, uvr: vec4(0.0, 1.0, 1.0, -1.0), a: Vec4::ZERO, b: Vec4::ZERO, c: Vec4::ZERO }));
        c.draw(0, 6, 1);
        self.draw(cam, aspect, None, px, Take::Rest);
        ctx().end_render_pass();
    }
    /// Renders normals and depth of the opaque objects; returns false when the existing image is still valid.
    pub fn outlines_due(&mut self, cam: &Cam, px: Vec2, fresh: bool) -> bool {
        self.key = self.sight(cam, px);
        let due = fresh || self.edge_key != self.key || !crate::phone::saving();
        self.edge_key = self.key;
        due
    }
    fn sun_eye(dir: Vec3) -> Vec3 { vec3(0.0, -120.0, 100.0) - dir * 1500.0 }
    /// Draws the opaque objects in one simple pass: distances for shadows, or normals and depth for outlines.
    fn low_pass(&self, vp: Mat4, a: Vec4, eye: bool) {
        let c = ctx();
        let row = |i: usize| vec4(vp.x_axis[i], vp.y_axis[i], vp.z_axis[i], vp.w_axis[i]);
        let pl: Vec<Vec4> = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].iter().map(|p| *p / p.truncate().length().max(1e-6)).collect();
        let mut bind = Bindings { vertex_buffers: vec![self.vb], index_buffer: self.ib, images: vec![self.white] };
        let mut last = usize::MAX;
        for (it, (there, m, ce)) in self.items.iter().zip(&self.st) {
            if !there || !eye && !it.cast { continue }
            let Kind::Mesh(parts, _) = &it.kind else { continue };
            let (m, ce) = (*m, *ce);
            if !pl.iter().all(|q| q.truncate().dot(ce) + q.w > -it.r) { continue }
            for (mi, first, count) in parts {
                let Some(mt) = self.mats.get(*mi) else { continue };
                if mt.base == "M_Outline" || mt.base.contains("ChromaKey") || mt.blend >= 2 || mt.base == "BlackUnlitMaterial" && !eye { continue }
                bind.images[0] = if mt.blend == 1 { self.tex[*mi].unwrap_or(self.white) } else { self.white };
                // light passes through the back faces of one-sided panels, as in Unreal Engine
                let k = if eye || mt.two { 0 } else if m.determinant() < 0.0 { 2 } else { 1 };
                if k != last { c.apply_pipeline(&self.low[k]); last = k }
                c.apply_bindings(&bind);
                c.apply_uniforms(UniformsSource::table(&Low { mvp: vp * m, model: m, uvr: vec4(0.0, 0.0, 1.0, 1.0), a, b: vec4(eye as u8 as f32, if mt.blend == 1 { 0.33 } else { 0.0 }, 0.0, 0.0), c: Vec4::ZERO }));
                c.draw(*first, *count, 1);
            }
        }
    }
    /// Renders normals and depth of the opaque objects, for the black outlines and the depth of field.
    pub fn outline_pass(&self, cam: &Cam, aspect: f32) { let f = cam.axes().0; self.low_pass(cam.view_proj(aspect), f.extend(-f.dot(cam.pos)), true) }
    /// Updates the shadow maps of all lights when something in the room has moved.
    pub fn shadows(&mut self) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for l in &self.levels { l.on.hash(&mut h) }
        (self.cast, self.grade).hash(&mut h);
        let mut o: Vec<_> = self.over.iter().filter(|(_, v)| v.0 || v.1 != Mat4::IDENTITY).collect();
        o.sort_by(|a, b| a.0.cmp(b.0));
        for (k, v) in o { if k.starts_with('?') { continue } k.hash(&mut h); v.0.hash(&mut h); if !v.0 { for x in v.1.to_cols_array() { ((x * 50.0) as i32).hash(&mut h) } } }
        let key = h.finish() | 1;
        if key == self.dark_key { return }
        let firm = { let mut h = std::collections::hash_map::DefaultHasher::new(); for l in &self.levels { l.on.hash(&mut h) } (self.cast, self.grade).hash(&mut h); let mut o: Vec<_> = self.over.iter().filter(|(k, v)| v.0 && !k.starts_with('?')).map(|(k, _)| k).collect(); o.sort(); o.hash(&mut h); h.finish() };
        let now = macroquad::prelude::get_time();
        if crate::phone::small() && crate::phone::saving() && self.dark_at.0 == firm && now - self.dark_at.1 < 0.1 { return }
        self.dark_at = (firm, now);
        self.dark_key = key;
        for l in &mut self.levels { for a in &mut l.lamps { a.tile = Vec4::ZERO } }
        if !self.cast { return }
        let size = self.dark_size();
        if self.dark.as_ref().is_none_or(|d| d.texture.width() as u32 != size) {
            let t = macroquad::prelude::render_target_ex(size, size, macroquad::prelude::RenderTargetParams { sample_count: 1, depth: true });
            t.texture.set_filter(FilterMode::Nearest);
            self.dark = Some(t);
        }
        let mut list = vec![];
        for (li, l) in self.levels.iter().enumerate() { if l.on { for (k, a) in l.lamps.iter().enumerate() { if a.cast && a.col.max_element() > 0.0 { list.push((li, k)) } } } }
        let n = (list.len() as f32).sqrt().ceil().max(1.0) as usize;
        let px = size as usize / n;
        let pass = self.dark.as_ref().unwrap().render_pass.raw_miniquad_id();
        let c = ctx();
        solid();
        c.begin_pass(Some(pass), PassAction::clear_color(1.0, 1.0, 1.0, 1.0));
        for (q, (li, k)) in list.iter().enumerate() {
            let a = self.levels[*li].lamps[*k].clone();
            let (x, y) = (q % n * px, q / n * px);
            let d = a.dir;
            let r = d.cross(if d.z.abs() > 0.9 { Vec3::X } else { Vec3::Z }).normalize();
            let up = r.cross(d);
            let (at, t, proj) = if a.kind == 2 { let t = 700.0; (Self::sun_eye(d), t, Mat4::orthographic_rh_gl(-t, t, -t, t, 1.0, 3000.0)) } else { let t = a.outer.acos().min(73f32.to_radians()).tan(); (a.pos, t, Mat4::perspective_rh_gl(2.0 * t.atan(), 1.0, 2.0, 3000.0)) };
            let v = Mat4::from_cols(vec4(r.x, up.x, -d.x, 0.0), vec4(r.y, up.y, -d.y, 0.0), vec4(r.z, up.z, -d.z, 0.0), vec4(-r.dot(at), -up.dot(at), d.dot(at), 1.0));
            c.apply_viewport(x as i32, y as i32, px as i32, px as i32);
            c.apply_scissor_rect(x as i32, y as i32, px as i32, px as i32);
            self.low_pass(proj * v, d.extend(-d.dot(at)), false);
            let z = size as f32;
            self.levels[*li].lamps[*k].tile = vec4(x as f32 / z, y as f32 / z, px as f32 / z, t);
        }
        c.end_render_pass();
    }
    /// Draws everything into the current render pass.
    /// `mirror` = plane (normal towards the visible side) for a reflected view; `px` = size of the image.
    pub fn draw(&mut self, cam: &Cam, aspect: f32, mirror: Option<Vec4>, px: Vec2, take: Take) {
        let flip = mirror.map(|q| { let n = q.truncate(); Mat4::from_translation(n * -2.0 * q.w) * Mat4::from_cols((Vec3::X - n * 2.0 * n.x).extend(0.0), (Vec3::Y - n * 2.0 * n.y).extend(0.0), (Vec3::Z - n * 2.0 * n.z).extend(0.0), Vec4::W) });
        let eye = flip.map(|f| f.transform_point3(cam.pos)).unwrap_or(cam.pos);
        let vp = cam.view_proj(aspect) * flip.unwrap_or(Mat4::IDENTITY);
        let grade = if mirror.is_some() { 0 } else { self.grade };
        let shapes = *self.shapes[grade].get_or_insert_with(|| shapes(grade));
        let keep = mirror.map(|_| self.extra.clone());
        let c = ctx();
        let row = |i: usize| vec4(vp.x_axis[i], vp.y_axis[i], vp.z_axis[i], vp.w_axis[i]);
        let pl: Vec<Vec4> = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1), row(3) + row(2)].iter().map(|p| *p / p.truncate().length()).collect();
        let seen = |p: Vec3, r: f32| pl.iter().all(|q| q.truncate().dot(p) + q.w > -r);
        let mut u = Uni { mvp: vp, model: Mat4::IDENTITY, uvr: vec4(0.0, 0.0, 1.0, 1.0), tint: Vec4::ONE, p: Vec4::ZERO, eye: eye.extend(self.gain), amb: self.amb.extend(1.0), fog: self.fog, sun: self.sun.extend(1.0 / self.dark_size() as f32), haze: vec4(if cam.pos.z < -200.0 { -594.0 } else { 0.0 }, self.haze.y, 0.0, 0.0), lt: [Vec4::ZERO; LAMPS], lr: [Vec4::ZERO; LAMPS], lp: [Vec4::ZERO; LAMPS], ld: [Vec4::ZERO; LAMPS], lc: [Vec4::ZERO; LAMPS], refl: Vec4::ZERO, clip: mirror.map(|q| q - Vec4::W * 0.6).unwrap_or(Vec4::W) };
        let mut late: Vec<(f32, usize, usize)> = vec![];
        self.drawn = 0;
        // front to back, so that the GPU can reject hidden pixels early
        let mut near: Vec<(f32, usize)> = self.items.iter().enumerate().map(|(i, it)| ((it.c - eye).length() - it.r, i)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let dark = self.dark.as_ref().map(|d| d.texture.raw_miniquad_id()).unwrap_or(self.white);
        let mut bind = Bindings { vertex_buffers: vec![self.vb], index_buffer: self.ib, images: vec![self.white, dark, self.white] };
        let see: [TextureId; 2] = std::array::from_fn(|i| if self.mir_on[i] && mirror.is_none() { self.mir[i].as_ref().map(|m| m.texture.raw_miniquad_id()).unwrap_or(self.white) } else { self.white });
        for pass in 0..2 {
            if pass == 0 { solid() }
            if pass == 1 && take == Take::Solid { break }
            let n = if pass == 0 { self.items.len() } else { late.sort_by(|a, b| b.0.total_cmp(&a.0)); late.len() };
            for k in 0..n {
                let i = if pass == 0 { near[k].1 } else { late[k].1 };
                let it = &self.items[i];
                let (there, m, ce) = self.st[i];
                if !there { continue }
                match &it.kind {
                    Kind::Mesh(parts, _) => {
                        if !seen(ce, it.r) { continue }
                        let side = mirror.map(|q| q.truncate().dot(ce) + q.w);
                        if side.is_some_and(|s| s < -it.r) || mirror.is_some() && self.glass == Some(i) { continue }
                        let mut lit = false;
                        for (pi, (mi, first, count)) in parts.iter().enumerate() {
                            if pass == 1 && pi != late[k].2 { continue }
                            let Some(mt) = self.mats.get(*mi) else { continue };
                            if mt.base.contains("ChromaKey") {
                                let Some(v) = &self.fam else { continue };
                                if pass == 0 { late.push(((ce - eye).length(), i, pi)); continue }
                                let v = v.borrow();
                                let Some(t) = v.tex else { continue };
                                bind.images = t.to_vec();
                                u.model = m; u.mvp = vp * m; u.uvr = vec4(0.0, 0.0, 1.0, 1.0); u.p = vec4(1.0, 0.0, 0.0, 0.0); u.tint = self.fam_tint.extend(1.0);
                                c.apply_pipeline(&self.film); sheer(); c.apply_bindings(&bind); c.apply_uniforms(UniformsSource::table(&u)); c.draw(*first, *count, 1);
                                bind.images = vec![self.white, dark, self.white];
                                continue;
                            }
                            if mt.base == "M_Outline" { continue }
                            if pass == 0 && mt.blend >= 2 { late.push(((ce - eye).length(), i, pi)); continue }
                            if pass == 0 && take == Take::Rest { continue }
                            if !lit { self.lamps_of(i, &mut u); u.model = m; u.mvp = vp * m; lit = true }
                            let black = mt.base == "BlackUnlitMaterial" || self.blank.contains(&mt.name.as_str());
                            u.tint = vec4(mt.tint[0], mt.tint[1], mt.tint[2], mt.tint[3] * if mt.base.contains("Halo") || mt.base.contains("Shaft") { 0.12 } else if mt.base.contains("Tube") || mt.base.contains("Translucent") { 0.25 } else { 1.0 });
                            // light beam over the stool: thin and warm
                            if mt.base.contains("ShaftCone") { u.tint = vec4(1.0, 0.80, 0.60, 0.045) }
                            let peak = u.tint.x.max(u.tint.y).max(u.tint.z);
                            if peak > 1.5 { u.tint = (u.tint.truncate() / (u.tint.truncate() + peak * 0.12) * 1.1).extend(1.0) }
                            // a strongly overexposed light clips to white and keeps only a slight tint
                            if peak > 300.0 { u.tint = vec4(1.0, 0.90, 0.98, 1.0) }
                            if black { u.tint = vec4(0.0, 0.0, 0.0, 1.0) }
                            if mt.base == "M_BoardLiquid" { u.tint = if mt.name.contains("Fam") { vec4(1.0, 0.05, 0.42, 1.0) } else { vec4(0.1, 0.95, 0.45, 1.0) } }
                            u.p = vec4(if mt.unlit || black || it.lit { 1.0 } else { 0.0 }, if mt.blend == 1 { 0.33 } else { 0.0 }, if mt.base == "M_BoardLiquid" { 0.55 } else { 0.0 }, if mt.two { 1.0 } else { 0.0 });
                            if mt.name.contains("Smoke") { u.p.x = 2.0; u.tint = vec4(0.16, 0.03, 0.10, 0.5) }
                            if mt.base.contains("FrozenMirror") { u.p.x = 3.0 }
                            if mt.base.contains("EyeHalo") { u.p.x = 2.0; u.tint = vec4(1.0, 0.05, 0.16, 0.8) }
                            if mt.base.contains("BoardEye_") { u.tint = vec4(1.0, 0.12, 0.2, 1.0) }
                            u.refl = if mirror.is_none() && self.mir_on[0] && matches!(mt.name.as_str(), "MI_Floor01" | "MI_Tiles01") { vec4(1.0 / px.x, 1.0 / px.y, 1.0, 0.0) } else if mirror.is_none() && self.mir_on[1] && mt.name == "MI_Mirror" { vec4(1.0 / px.x, 1.0 / px.y, 0.9, 1.0) } else { Vec4::ZERO };
                            bind.images[2] = if u.refl.w > 0.5 { see[1] } else if u.refl.z > 0.0 { see[0] } else { self.white };
                            let cut = (mt.blend != 0 || side.is_some_and(|s| s < it.r)) as usize;
                            bind.images[0] = if mt.base == "M_BoardLiquid" { self.white } else { self.tex[*mi].unwrap_or(self.white) };
                            c.apply_pipeline(&shapes[cut][match mt.blend { 2 => 2, 3 => 3, _ => if mt.two { 1 } else if (m.determinant() < 0.0) != mirror.is_some() { 4 } else { 0 } }]);
                            if mt.blend >= 2 { sheer() }
                            c.apply_bindings(&bind);
                            c.apply_uniforms(UniformsSource::table(&u));
                            c.draw(*first, *count, 1);
                            self.drawn += 1;
                        }
                    }
                    Kind::Flip(n) | Kind::Sprite(n) if pass == 0 && take != Take::Solid && !n.is_empty() => {
                        if !seen(m.w_axis.truncate(), 120.0) { continue }
                        let s = if matches!(it.kind, Kind::Flip(_)) { self.flip_sprite(n, self.frame_of(n, self.time + i as f32 * 0.13, true)) } else { n.clone() };
                        self.extra.push(Extra { m, what: What::Tex(format!("@{s}")), tint: it.tint, order: 0.0 });
                    }
                    _ => {}
                }
            }
        }
        if take == Take::Solid { return }
        // cards and videos standing in the room, back to front
        let mut ex = std::mem::take(&mut self.extra);
        // sort by view depth: a number in front of its bottle is drawn after it, whatever its height
        let ahead = { let f = cam.axes().0; flip.map(|m| m.transform_vector3(f)).unwrap_or(f) };
        let depth = |e: &Extra| (e.m.w_axis.truncate() - eye).dot(ahead);
        ex.sort_by(|a, b| depth(b).total_cmp(&depth(a)).then(a.order.total_cmp(&b.order)));
        u.refl = Vec4::ZERO;
        for e in &ex {
            u.tint = e.tint.into();
            u.p = vec4(1.0, 0.0, 0.0, 0.0);
            let whole = [-0.5, 0.5, 0.5, -0.5];
            let (tx, r, uv) = match &e.what {
                What::Tex(n) if n.starts_with('~') => { u.p.x = 2.0; let Some(t) = gfx::tex(&n[1..]) else { continue }; (vec![t.raw_miniquad_id()], whole, [0.0, 0.0, 1.0, 1.0]) }
                What::Tex(n) => match n.strip_prefix('@') { Some(s) => { let Some((t, r, uv)) = self.sprite(s) else { continue }; let Some(t) = gfx::tex(&t) else { continue }; (vec![t.raw_miniquad_id()], r, uv) } None => { let Some(t) = gfx::tex(n) else { continue }; (vec![t.raw_miniquad_id()], whole, [0.0, 0.0, 1.0, 1.0]) } },
                What::Flip(n, k) => { let Some((t, r, uv)) = self.sprite(&self.flip_sprite(n, *k)) else { continue }; let Some(t) = gfx::tex(&t) else { continue }; (vec![t.raw_miniquad_id()], r, uv) }
                What::Own(t) => (vec![*t], whole, [0.0, 0.0, 1.0, 1.0]),
                What::Film(v, key) => { let Some(t) = v.borrow().tex else { continue }; u.p.x = if *key { 1.0 } else { 0.0 }; (t.to_vec(), whole, [0.0, 0.0, 1.0, 1.0]) }
                What::Mesh(i, mo) => {
                    u.model = e.m; u.mvp = vp * e.m; u.uvr = vec4(0.0, 0.0, 1.0, 1.0); u.p.x = 0.0;
                    self.lamps(e.m.w_axis.truncate(), 10.0, &mut u);
                    for (mi, first, count) in &self.meshes[*i].1 { let q = mo.unwrap_or(*mi); bind.images[0] = self.tex.get(q).copied().flatten().unwrap_or(self.white); solid(); c.apply_pipeline(&shapes[1][1]); c.apply_bindings(&bind); c.apply_uniforms(UniformsSource::table(&u)); c.draw(*first, *count, 1) }
                    continue;
                }
            };
            // the unit quad lies in the x/z plane; its position comes from the sprite's own bounds
            let q = Mat4::from_cols(vec4(r[2] - r[0], 0.0, 0.0, 0.0), vec4(0.0, 1.0, 0.0, 0.0), vec4(0.0, 0.0, r[1] - r[3], 0.0), vec4(r[0], 0.0, r[3], 1.0));
            u.model = e.m * q;
            u.mvp = vp * u.model;
            u.uvr = vec4(uv[0], uv[1], uv[2] - uv[0], uv[3] - uv[1]);
            let own = matches!(e.what, What::Own(..));
            self.quad.images = tx;
            if !matches!(e.what, What::Film(..)) { self.quad.images.extend([dark, self.white]) }
            c.apply_pipeline(if matches!(e.what, What::Film(..)) { &self.film } else { &shapes[1][if own { 2 } else { 5 }] });
            sheer();
            c.apply_bindings(&self.quad);
            c.apply_uniforms(UniformsSource::table(&u));
            c.draw(0, 6, 1);
        }
        solid();
        // a reflection pass puts the object list back for the main pass
        if let Some(k) = keep { self.extra = k }
    }
    fn dark_size(&self) -> u32 { match (crate::phone::small(), self.grade) { (true, 0) => 1024, (true, _) => 2048, (_, 0) => 1024, (_, 1) => 2048, _ => 4096 } }
    /// Renders the reflections of the floor and the oval mirror into small textures.
    pub fn mirrors(&mut self, cam: &Cam, aspect: f32, px: Vec2, on: bool) {
        self.mir_on = [false; 2];
        if !on { return }
        let low = cam.pos.z < -200.0;
        let floor = vec4(0.0, 0.0, 1.0, if low { 594.0 } else { 0.0 });
        let glass = self.glass.map(|i| (self.items[i].c, self.items[i].r)).filter(|(c, r)| !low && cam.pos.y < c.y - 8.0 && (*c - cam.pos).length() < 700.0 && (*c - cam.pos).normalize().dot(cam.axes().0) > 0.45 - r / 400.0);
        for (k, plane) in [Some(floor), glass.map(|(c, _)| vec4(0.0, -1.0, 0.0, c.y - 1.0))].into_iter().enumerate() {
            let Some(q) = plane else { continue };
            let (w, h) = ((px.x / 2.0) as u32, (px.y / 2.0) as u32);
            if self.mir[k].as_ref().is_none_or(|m| m.texture.width() as u32 != w || m.texture.height() as u32 != h) {
                let t = macroquad::prelude::render_target_ex(w.max(8), h.max(8), macroquad::prelude::RenderTargetParams { sample_count: 1, depth: true });
                t.texture.set_filter(FilterMode::Linear);
                self.mir[k] = Some(t);
            }
            solid();
            ctx().begin_pass(Some(self.mir[k].as_ref().unwrap().render_pass.raw_miniquad_id()), PassAction::clear_color(0.0, 0.0, 0.0, 1.0));
            self.draw(cam, aspect, Some(q), vec2(w as f32, h as f32), Take::All);
            ctx().end_render_pass();
            self.mir_on[k] = true;
        }
    }
    /// All parts of the object at an interaction spot.
    pub fn whole(&self, at: Vec3) -> Vec<usize> { let Some(k) = self.hiding(at) else { return vec![] }; let (a, l) = (&self.items[k].actor, self.items[k].level); (0..self.items.len()).filter(|i| self.items[*i].level == l && self.items[*i].actor == *a && matches!(self.items[*i].kind, Kind::Mesh(..)) && !self.items[*i].hide).collect() }
    /// Renders the masks of the glowing objects in their colours; `edge` holds the depth of the whole room.
    pub fn mask_pass(&self, cam: &Cam, aspect: f32, edge: TextureId, px: Vec2) {
        let c = ctx();
        let vp = cam.view_proj(aspect);
        let f = cam.axes().0;
        let mut bind = Bindings { vertex_buffers: vec![self.vb], index_buffer: self.ib, images: vec![self.white, edge] };
        c.apply_pipeline(&self.mask);
        for (i, col) in &self.hot {
            let it = &self.items[*i];
            let (there, m, _) = self.st[*i];
            if !there { continue }
            let Kind::Mesh(parts, _) = &it.kind else { continue };
            for (mi, first, count) in parts {
                let Some(mt) = self.mats.get(*mi) else { continue };
                if mt.base == "M_Outline" || mt.blend >= 2 { continue }
                bind.images[0] = if mt.blend == 1 { self.tex[*mi].unwrap_or(self.white) } else { self.white };
                c.apply_bindings(&bind);
                c.apply_uniforms(UniformsSource::table(&Low { mvp: vp * m, model: m, uvr: vec4(0.0, 0.0, 1.0, 1.0), a: f.extend(-f.dot(cam.pos)), b: vec4(1.0 / px.x, 1.0 / px.y, if mt.blend == 1 { 0.33 } else { 0.0 }, 0.0), c: vec4(col[0], col[1], col[2], 1.0) }));
                c.draw(*first, *count, 1);
            }
        }
    }
}
