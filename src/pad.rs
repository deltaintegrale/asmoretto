// SPDX-License-Identifier: GPL-3.0-only
//! On-screen controls for exploring: a joystick (or direction pad), camera drag on the rest of the screen, double tap to confirm;
//! optional confirm and back buttons.
use crate::game::{design, view, Input, G};
use crate::gfx::{self, Face};
use crate::ui::Pointer;
use macroquad::prelude::*;

const PAD: Vec2 = Vec2::new(262.0, 800.0);
const ARM: f32 = 118.0;
/// Maximum travel of the joystick's knob.
const STICK: f32 = 122.0;
fn confirm() -> (Vec2, f32) { (vec2(design().w - 260.0, 850.0), 96.0) }
fn back() -> (Vec2, f32) { (vec2(design().w - 160.0, 640.0), 66.0) }
/// Touches that start this close to the edge of the screen are left to the system gestures (back, home).
pub const EDGE: f32 = 0.032;
/// Two short taps within this time and distance count as a confirmation.
const DOUBLE: (f64, f32) = (0.36, 190.0);
/// Touch id used for the mouse.
const MOUSE: u64 = u64::MAX;

#[derive(Clone, Copy, PartialEq)]
enum Job { Walk, Look, Confirm, Back, Dead }
struct Hold { id: u64, job: Job, from: Vec2, at: Vec2, since: f64, far: f32 }
pub struct Pad { pub on: bool, pub touch: bool, hold: Vec<Hold>, dir: Vec2, base: Vec2, start: Vec2, edge: bool, tap: (f64, Vec2) }
impl Pad {
    pub fn new() -> Self { Pad { on: true, touch: cfg!(target_os = "android"), hold: vec![], dir: Vec2::ZERO, base: PAD, start: Vec2::ZERO, edge: false, tap: (-9.0, Vec2::ZERO) } }
    pub fn clear(&mut self) { for h in &mut self.hold { h.job = Job::Dead } self.dir = Vec2::ZERO; self.base = PAD; self.tap.0 = -9.0 }
}
/// True for a position in the system gesture area.
pub fn at_edge(p: Vec2) -> bool { let (w, h) = (screen_width(), screen_height()); let m = EDGE * w.max(h); p.x < m || p.x > w - m || p.y > h - m * 0.8 }
fn job(g: &G, q: Vec2, raw: Vec2, finger: bool) -> Job {
    if finger && at_edge(raw) { return Job::Dead }
    if g.pad.on {
        if g.m.btn_act && q.distance(confirm().0) < confirm().1 * 1.2 { return Job::Confirm }
        if g.m.btn_back && q.distance(back().0) < back().1 * 1.25 { return Job::Back }
        if if g.m.cross { q.distance(PAD) < ARM * 1.95 } else if finger { q.x < design().w * 0.36 && q.y > 400.0 } else { q.distance(PAD) < STICK * 1.7 } { return Job::Walk }
    }
    Job::Look
}
/// Outside of exploration, only filters touches that start in the system gesture area.
pub fn guard(g: &mut G, p: &mut Pointer) {
    if touches().is_empty() && !cfg!(target_os = "android") { g.pad.edge = false; return }
    let (x, y) = mouse_position();
    if p.pressed { g.pad.edge = at_edge(vec2(x, y)) }
    if g.pad.edge { let gone = p.released; *p = Pointer { hover: false, pos: p.pos, start: p.start, ..Default::default() }; if gone { g.pad.edge = false } }
}
/// Scripted touches (frame, finger, 0 = down 1 = move 2 = up 3 = cancelled by the system, position), used by the self-test of the controls.
fn practice(g: &mut G, now: &mut Vec<(u64, TouchPhase, Vec2)>) {
    let f = g.frame;
    let v0 = view();
    let k = v0.w / design().w;
    let mut ids: Vec<u64> = g.fingers.iter().map(|x| x.1).collect(); ids.sort(); ids.dedup();
    for id in ids {
        let Some(l) = g.fingers.iter().filter(|x| x.1 == id && x.0 <= f).last() else { continue };
        if l.2 >= 2 && l.0 != f { continue }
        let ph = if l.0 == f { match l.2 { 0 => TouchPhase::Started, 1 => TouchPhase::Moved, 2 => TouchPhase::Ended, _ => TouchPhase::Cancelled } } else { TouchPhase::Stationary };
        now.push((id, ph, l.3 * k + vec2(v0.x, v0.y)));
    }
}
/// Scripted touch on a menu page, handled as a plain pointer.
pub fn press(g: &mut G, i: &mut Input) {
    let mut now = vec![];
    practice(g, &mut now);
    let v0 = view();
    let Some((_, ph, raw)) = now.first().copied() else { return };
    let q = (raw - vec2(v0.x, v0.y)) * (design().w / v0.w);
    let first = ph == TouchPhase::Started;
    let end = ph == TouchPhase::Ended;
    i.p = Pointer { hover: false, pos: q, start: if first { q } else { g.input.p.start }, pressed: first, released: end, down: !end };
    i.tap = end && (q - i.p.start).length() < 40.0;
}
/// Converts touches (or the mouse) into walking, looking, confirming and going back.
pub fn read(g: &mut G, i: &mut Input) {
    let v0 = view();
    let k = design().w / v0.w;
    let conv = |v: Vec2| (v - vec2(v0.x, v0.y)) * k;
    let mut now: Vec<(u64, TouchPhase, Vec2)> = touches().iter().map(|t| (t.id, t.phase, t.position)).collect();
    if !g.fingers.is_empty() { practice(g, &mut now) }
    let finger = !now.is_empty();
    if i.walk != Vec2::ZERO && !finger { g.pad.on = cfg!(target_os = "android") }
    if finger { g.pad.on = true; g.pad.touch = true }
    else {
        let m: Vec2 = mouse_position().into();
        if i.p.pressed { now.push((MOUSE, TouchPhase::Started, m)) } else if i.p.released { now.push((MOUSE, TouchPhase::Ended, m)) } else if i.p.down { now.push((MOUSE, TouchPhase::Moved, m)) }
    }
    g.pad.hold.retain(|h| now.iter().any(|n| n.0 == h.id));
    let mut p = Pointer { hover: i.p.hover && !finger, pos: i.p.pos, start: g.pad.start, ..Default::default() };
    g.pad.dir = Vec2::ZERO;
    for (id, ph, raw) in now {
        let q = conv(raw);
        if ph == TouchPhase::Started {
            let mut j = job(g, q, raw, finger);
            if matches!(j, Job::Walk | Job::Look) && g.pad.hold.iter().any(|h| h.job == j) { j = Job::Dead }
            g.pad.hold.retain(|h| h.id != id);
            g.pad.hold.push(Hold { id, job: j, from: q, at: q, since: g.t, far: 0.0 });
            // the joystick appears where the thumb touches
            if j == Job::Walk { g.pad.base = if g.m.cross || q.distance(PAD) < STICK * 0.7 { PAD } else { vec2(q.x.max(STICK + 60.0), q.y.min(1080.0 - STICK - 30.0)) } }
            match j { Job::Confirm => i.act = true, Job::Back => i.back = true, Job::Look => { p.pos = q; p.start = q; g.pad.start = q; p.pressed = true; p.down = true } _ => {} }
        }
        let Some(n) = g.pad.hold.iter().position(|h| h.id == id) else { continue };
        let h = &mut g.pad.hold[n];
        let was = std::mem::replace(&mut h.at, q);
        h.far = h.far.max(q.distance(h.from));
        let (j, quick) = (h.job, h.far < 40.0 && g.t - h.since < 0.3);
        let end = matches!(ph, TouchPhase::Ended | TouchPhase::Cancelled);
        match j {
            Job::Walk if !end => {
                let v = q - g.pad.base;
                if g.m.cross { if v.length() > 30.0 { let v = v.normalize(); g.pad.dir = vec2(v.x, -v.y) } }
                else { let l = (v.length() / STICK).min(1.0); if l > 0.14 { let v = v.normalize() * ((l - 0.14) / 0.76).min(1.0); g.pad.dir = vec2(v.x, -v.y) } }
            }
            Job::Look => {
                p.pos = q; p.down = !end; p.released = ph == TouchPhase::Ended; i.look = (q - was) * 0.16;
                if ph == TouchPhase::Ended && id != MOUSE {
                    if quick && g.t - g.pad.tap.0 < DOUBLE.0 && q.distance(g.pad.tap.1) < DOUBLE.1 { i.act = true; g.pad.tap.0 = -9.0 }
                    else { g.pad.tap = (if quick { g.t } else { -9.0 }, q) }
                }
            }
            _ => {}
        }
        if end { g.pad.hold.retain(|h| h.id != id); if j == Job::Walk { g.pad.base = PAD } }
    }
    if g.pad.dir != Vec2::ZERO { i.walk = g.pad.dir }
    i.tap = p.released && (p.pos - p.start).length() < 40.0 || is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter);
    i.p = p;
}
/// Draws the controls; `can` = there is something to confirm.
pub fn draw(g: &G, can: bool) {
    if !g.pad.on || !(g.pad.touch || g.m.btn_act || g.m.btn_back) { return }
    let ink = |a: f32| Color::new(1.0, 1.0, 1.0, a);
    let plate = |a: f32| Color::new(0.03, 0.01, 0.05, a);
    let red = |a: f32| Color::new(0.93, 0.03, 0.36, a);
    let held = |j: Job| g.pad.hold.iter().any(|h| h.job == j);
    let d = g.pad.dir;
    if g.m.cross {
        gfx::disc(PAD, ARM * 1.72, plate(0.28));
        for u in [vec2(0.0, -1.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0)] {
            let hot = d.dot(vec2(u.x, -u.y)) > 0.5;
            let c = PAD + u * ARM * 0.98;
            let s = ARM * 0.86;
            gfx::round_rect(Rect::new(c.x - s / 2.0 - 4.0, c.y - s / 2.0 - 4.0, s + 8.0, s + 8.0), 24.0, ink(if hot { 0.9 } else { 0.38 }));
            gfx::round_rect(Rect::new(c.x - s / 2.0, c.y - s / 2.0, s, s), 20.0, if hot { red(0.92) } else { plate(0.82) });
            let n = vec2(-u.y, u.x);
            draw_triangle(c + u * 24.0, c - u * 14.0 + n * 25.0, c - u * 14.0 - n * 25.0, ink(if hot { 1.0 } else { 0.85 }));
        }
    } else {
        let on = held(Job::Walk);
        let (b, a) = (g.pad.base, if on { 1.0 } else { 0.55 });
        gfx::ring(b, STICK + 26.0, 5.0, ink(0.5 * a));
        gfx::disc(b, STICK + 22.0, plate(0.42 * a));
        let k = b + vec2(d.x, -d.y) * STICK * 0.82;
        gfx::disc(k, 62.0, ink(0.75 * a));
        gfx::disc(k, 56.0, if on { red(0.95) } else { plate(0.85) });
    }
    let round = |c: Vec2, r: f32, hot: bool, a: f32| { gfx::disc(c, r + 5.0, ink(0.45 * a + if hot { 0.4 } else { 0.0 })); gfx::disc(c, r, if hot { red(0.95) } else { plate(0.85) }) };
    if g.m.btn_act {
        let c = confirm();
        let pulse = if can { 6.0 * (0.5 + 0.5 * (g.t as f32 * 4.0).sin()) } else { 0.0 };
        round(c.0, c.1 + pulse, held(Job::Confirm), if can { 1.0 } else { 0.35 });
        let w = gfx::width("E", Face::Heading, 104.0);
        gfx::text("E", c.0.x - w / 2.0, c.0.y - 62.0, Face::Heading, 104.0, ink(if can { 1.0 } else { 0.4 }), None);
    }
    if g.m.btn_back {
        let (c, r) = back();
        round(c, r, held(Job::Back), 0.8);
        // back arrow
        let (t, i) = (8.0, ink(0.92));
        draw_triangle(c + vec2(-34.0, -12.0), c + vec2(-6.0, -34.0), c + vec2(-6.0, 10.0), i);
        draw_line(c.x - 8.0, c.y - 12.0, c.x + 16.0, c.y - 12.0, t, i);
        let arc: Vec<Vec2> = (0..=12).map(|k| { let a = -std::f32::consts::FRAC_PI_2 + k as f32 / 12.0 * std::f32::consts::PI; c + vec2(16.0, 7.0) + vec2(a.cos(), a.sin()) * 19.0 }).collect();
        for w in arc.windows(2) { draw_line(w[0].x, w[0].y, w[1].x, w[1].y, t, i) }
        draw_line(c.x + 16.0, c.y + 26.0, c.x - 20.0, c.y + 26.0, t, i);
    }
}
