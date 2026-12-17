// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Mascote da tela de bloqueio: a iguana albina pastel (port do código egui original).
//!
//! Coluna de 20 segmentos que segue a cabeça, quatro patas articuladas com passos alternados, cabeça esculpida com olhos que
//! piscam, crista dorsal e escamas. Passeia por destinos aleatórios, faz pausas e, enquanto se digita a senha, vai espiar
//! embaixo do campo de senha. Tudo é cálculo puro; só `draw` toca no cairo.
use cairo::Context;
use std::f64::consts::{PI, TAU};
use std::ops::{Add, Mul, Sub};

const NUM_SEGMENTS: usize = 20;
const BASE_SEGMENT_DIST: f64 = 10.2;
const SPEED: f64 = 1.0;

pub type Rgba = [u8; 4];

/// Cores do mascote. `albina` é a paleta pastel original; `tema` pinta a mesma iguana com a paleta do matugen.
#[derive(Clone, Debug)]
pub struct Colors {
    pub main: Rgba,
    pub shadow: Rgba,
    pub crest: Rgba,
    pub pink: Rgba,
    pub outline: Rgba,
    pub iris: Rgba,
    pub pupil: Rgba,
    pub scale: Rgba,
    pub ground: Rgba,
    pub limb: Rgba,
    pub stripe: Rgba,
    pub mouth: Rgba,
    pub white: Rgba,
}

impl Colors {
    pub fn albina() -> Self {
        Self {
            main: [242, 238, 240, 255],
            shadow: [221, 212, 216, 255],
            crest: [255, 249, 251, 255],
            pink: [229, 130, 160, 255],
            outline: [168, 155, 162, 255],
            iris: [184, 58, 94, 255],
            pupil: [71, 19, 35, 255],
            scale: [182, 166, 175, 61],
            ground: [0, 0, 0, 66],
            limb: [0, 0, 0, 51],
            stripe: [229, 130, 160, 122],
            mouth: [168, 155, 162, 140],
            white: [255, 255, 255, 255],
        }
    }

    /// `get(nome)` devolve "#rrggbb" da paleta do serp.
    pub fn tema(get: &dyn Fn(&str) -> Option<String>) -> Self {
        let g = |k: &str, d: &str| hex(&get(k).unwrap_or_else(|| d.to_string()));
        let (pr, tx, bg) = (g("primary", "#cba6f7"), g("text", "#cdd6f4"), g("bg", "#181825"));
        let main = mix(tx, pr, 0.14);
        let rgba = |c: [u8; 3], a: u8| [c[0], c[1], c[2], a];
        let mut c = Self::albina();
        c.main = rgba(main, 255);
        c.shadow = rgba(mix(main, bg, 0.22), 255);
        c.crest = rgba(mix(main, [255, 255, 255], 0.6), 255);
        c.pink = rgba(pr, 255);
        c.outline = rgba(mix(bg, tx, 0.42), 255);
        c.iris = rgba(mix(pr, bg, 0.3), 255);
        c.pupil = rgba(mix(bg, [0, 0, 0], 0.55), 255);
        c.scale = rgba(mix(main, bg, 0.4), 61);
        c.stripe = rgba(pr, 122);
        c.mouth = rgba(mix(bg, tx, 0.42), 140);
        c
    }
}

pub fn hex(h: &str) -> [u8; 3] {
    let h = h.trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(128);
    [p(0), p(2), p(4)]
}

fn mix(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let f = |i: usize| (a[i] as f64 * (1.0 - t) + b[i] as f64 * t) as u8;
    [f(0), f(1), f(2)]
}

// ───────────────────────── vetores ─────────────────────────
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V(pub f64, pub f64);
impl Add for V {
    type Output = V;
    fn add(self, o: V) -> V {
        V(self.0 + o.0, self.1 + o.1)
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        V(self.0 - o.0, self.1 - o.1)
    }
}
impl Mul<f64> for V {
    type Output = V;
    fn mul(self, k: f64) -> V {
        V(self.0 * k, self.1 * k)
    }
}
impl V {
    fn len(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn norm0(self) -> V {
        let d = self.len();
        if d < 1e-6 { V(0.0, 0.0) } else { V(self.0 / d, self.1 / d) }
    }
    fn lerp(self, o: V, t: f64) -> V {
        self + (o - self) * t
    }
    fn fwd_or_x(self) -> V {
        let n = self.norm0();
        if n == V(0.0, 0.0) { V(1.0, 0.0) } else { n }
    }
}

fn wrap_angle(mut a: f64) -> f64 {
    while a > PI {
        a -= TAU;
    }
    while a < -PI {
        a += TAU;
    }
    a
}

fn quad(p0: V, p1: V, p2: V, t: f64) -> V {
    let u = 1.0 - t;
    V(u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0, u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1)
}

fn sample_quad(out: &mut Vec<V>, p0: V, p1: V, p2: V, steps: usize) {
    for i in 0..steps {
        out.push(quad(p0, p1, p2, i as f64 / steps as f64));
    }
}

fn sample_cubic(out: &mut Vec<V>, p0: V, p1: V, p2: V, p3: V, steps: usize) {
    for i in 0..steps {
        let t = i as f64 / steps as f64;
        let u = 1.0 - t;
        out.push(V(
            u.powi(3) * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t.powi(3) * p3.0,
            u.powi(3) * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t.powi(3) * p3.1,
        ));
    }
}

/// XorShift64: sem dependências.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 40) as f64 / (1u64 << 24) as f64
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f()
    }
}

#[derive(Clone, Copy)]
struct Leg {
    pos: V,
    start: V,
    target: V,
    ang: f64,
    a0: f64,
    a1: f64,
    prog: f64,
    front: bool,
    side: f64,
}

impl Leg {
    fn new(front: bool, side: f64) -> Self {
        Self { pos: V(0.0, 0.0), start: V(0.0, 0.0), target: V(0.0, 0.0), ang: side * 0.25, a0: side * 0.25, a1: side * 0.25, prog: 1.0, front, side }
    }
}

fn body_radius(t: f64) -> f64 {
    if t < 0.14 {
        11.2 + (t / 0.14) * 3.8
    } else if t < 0.32 {
        15.0 + ((t - 0.14) / 0.18) * 4.5
    } else if t < 0.52 {
        19.5 - ((t - 0.32) / 0.20) * 6.5
    } else {
        let tt = (t - 0.52) / 0.48;
        (13.0 * (1.0 - tt * 0.88).powf(1.15)).max(1.8)
    }
}

pub struct Iguana {
    w: f64,
    h: f64,
    s: f64,
    spine: Vec<V>,
    head_angle: f64,
    vel: V,
    walk_phase: f64,
    target: V,
    pause: f64,
    retarget: f64,
    t: f64,
    pub happy: f64,
    /// dormindo: para de andar, fecha os olhos e solta "Zzz"
    pub sleeping: bool,
    /// segundos de bravura que faltam (senha errada)
    angry: f64,
    legs: [Leg; 4],
    rng: Rng,
}

impl Iguana {
    /// `w` x `h` = área em que passeia; `scale` = 1.25 é o tamanho do desenho original.
    pub fn new(w: f64, h: f64, scale: f64, seed: u64) -> Self {
        let mut g = Self {
            w,
            h,
            s: scale,
            spine: vec![],
            head_angle: 0.0,
            vel: V(0.0, 0.0),
            walk_phase: 0.0,
            target: V(w / 2.0, h / 2.0),
            pause: 0.0,
            retarget: 0.0,
            t: 0.0,
            happy: 0.0,
            sleeping: false,
            angry: 0.0,
            legs: [Leg::new(true, -1.0), Leg::new(true, 1.0), Leg::new(false, -1.0), Leg::new(false, 1.0)],
            rng: Rng(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed }),
        };
        let (sx, sy) = (w * 0.48, h * 0.65);
        g.spine = (0..NUM_SEGMENTS).map(|i| V(sx - i as f64 * BASE_SEGMENT_DIST * scale, sy + (i as f64 * 0.35).sin() * 11.0)).collect();
        g.waypoint();
        g.update_legs(1.0, true);
        g
    }

    /// Fica brava por alguns segundos (andar mais rápido, olhos estreitos, sobrancelhas).
    pub fn anger(&mut self) {
        self.angry = 2.6;
        self.sleeping = false;
    }

    pub fn is_angry(&self) -> bool {
        self.angry > 0.0
    }

    fn waypoint(&mut self) {
        let (mx, my) = ((self.w * 0.14).max(110.0), (self.h * 0.14).max(110.0));
        let (x0, x1) = (mx, (self.w - mx).max(mx + 10.0));
        let (y0, y1) = (my, (self.h - my).max(my + 10.0));
        let mut cand = V(self.rng.range(x0, x1), self.rng.range(y0, y1));
        for _ in 0..5 {
            if (cand - self.spine[0]).len() > 180.0 {
                break;
            }
            cand = V(self.rng.range(x0, x1), self.rng.range(y0, y1));
        }
        self.target = cand;
        self.retarget = self.rng.range(4.5, 9.0);
    }

    fn update_legs(&mut self, dt: f64, snap: bool) {
        let s = self.s;
        let speed = self.vel.len();
        let moving = speed > 6.0;
        for idx in 0..4 {
            let (front, side) = (self.legs[idx].front, self.legs[idx].side);
            let ai = if front { 3 } else { 9 };
            let anchor = self.spine[ai];
            let fwd = (self.spine[ai - 1] - anchor).fwd_or_x();
            let right = V(-fwd.1, fwd.0);
            let shift = if front { 0.0 } else { PI };
            let girdle = (self.walk_phase + shift).sin() * 1.8 * s * (speed / 60.0).min(1.0);
            let shoulder = anchor + right * (side * 5.5 * s + girdle);
            let lateral = if front { 22.0 } else { 24.0 } * s * side;
            let fo = if front { 8.5 } else { -3.0 } * s;
            let ideal = shoulder + right * lateral + fwd * fo;
            if snap {
                let a = fwd.1.atan2(fwd.0) + side * 0.25;
                let l = &mut self.legs[idx];
                *l = Leg { pos: ideal, start: ideal, target: ideal, ang: a, a0: a, a1: a, prog: 1.0, front, side };
                continue;
            }
            let dist = (self.legs[idx].pos - ideal).len();
            let thresh = if moving { 19.5 } else { 13.5 } * s;
            let adj = if idx == 0 || idx == 3 { 1 } else { 0 };
            let other_moving = self.legs[adj].prog < 0.65;
            if self.legs[idx].prog >= 1.0 && dist > thresh && !other_moving {
                let lead = if moving { self.vel.norm0() * (15.0 * s).min(speed * 0.14) } else { V(0.0, 0.0) };
                let l = &mut self.legs[idx];
                l.prog = 0.0;
                l.start = l.pos;
                l.a0 = l.ang;
                l.target = ideal + lead;
                l.a1 = fwd.1.atan2(fwd.0) + side * if front { 0.22 } else { 0.36 };
            }
            if self.legs[idx].prog < 1.0 {
                let l = &mut self.legs[idx];
                let step = (4.6 + speed * 0.018) * SPEED;
                l.prog = (l.prog + dt * step).min(1.0);
                let p = l.prog;
                let ease = if p < 0.5 { 4.0 * p * p * p } else { 1.0 - (-2.0 * p + 2.0).powi(3) / 2.0 };
                let arc = (p * PI).sin() * 4.5 * s * side;
                l.pos = l.start.lerp(l.target, ease) + right * arc;
                l.ang = l.a0 + wrap_angle(l.a1 - l.a0) * ease;
            }
        }
    }

    /// `pill` = (x, y, w, h) do campo de senha, no mesmo sistema de coordenadas do mascote.
    pub fn step(&mut self, dt: f64, typing: bool, pill: Option<(f64, f64, f64, f64)>) {
        self.t += dt;
        self.happy = (self.happy - dt).max(0.0);
        self.angry = (self.angry - dt).max(0.0);
        let s = self.s;
        let head = self.spine[0];
        if self.pause > 0.0 {
            self.pause = (self.pause - dt).max(0.0);
        } else {
            self.retarget -= dt;
            if (self.target - head).len() < 32.0 * s || self.retarget <= 0.0 {
                if self.rng.f() < 0.65 {
                    self.pause = self.rng.range(1.2, 3.2);
                }
                self.waypoint();
            }
        }
        let target = match (typing, pill) {
            (true, Some((x, y, w, h))) => V(x + w / 2.0 + (self.t * 2.5).sin() * 28.0, y + h + 44.0 * s),
            _ => self.target,
        };
        let to_t = target - head;
        let dist = to_t.len();
        let typing = typing && pill.is_some();
        let stop = if typing { 14.0 } else { 24.0 * s };
        let boost = if self.angry > 0.0 { 1.55 } else { 1.0 }; // brava: pisa mais forte
        let want = if self.sleeping {
            0.0
        } else if !typing && self.pause > 0.0 {
            0.0
        } else if dist > stop {
            (135.0 * SPEED * boost).min((dist - stop) * 1.9 * SPEED * boost)
        } else {
            0.0
        };
        let d = if dist > 1e-4 { V(to_t.0 / dist, to_t.1 / dist) } else { V(1.0, 0.0) };
        let diff = wrap_angle(d.1.atan2(d.0) - self.head_angle);
        self.head_angle += diff * (dt * 3.6 * SPEED).min(1.0);
        let ratio = want / (135.0 * SPEED * boost);
        self.walk_phase += dt * (3.6 + ratio * 6.0) * SPEED;
        let ang = self.head_angle + self.walk_phase.sin() * 0.22 * ratio;
        let dv = V(ang.cos() * want, ang.sin() * want);
        self.vel = self.vel.lerp(dv, (dt * 5.0).min(1.0));
        self.spine[0] = head + self.vel * dt;
        let seg = BASE_SEGMENT_DIST * s;
        for i in 1..NUM_SEGMENTS {
            let prev = self.spine[i - 1];
            let mut dr = self.spine[i] - prev;
            if i > 7 {
                let wag = (self.t * 2.2 - i as f64 * 0.45).sin() * 0.035 * (i as f64 / NUM_SEGMENTS as f64);
                let (sw, cw) = wag.sin_cos();
                dr = V(dr.0 * cw - dr.1 * sw, dr.0 * sw + dr.1 * cw);
            }
            let dl = dr.len();
            let nd = if dl > 1e-4 { V(dr.0 / dl, dr.1 / dl) } else { V(-1.0, 0.0) };
            self.spine[i] = prev + nd * seg;
        }
        self.update_legs(dt, false);
    }

    /// Retângulo (x, y, w, h) que contém o mascote inteiro neste quadro (com folga para patas e sombras).
    pub fn bbox(&self) -> (f64, f64, f64, f64) {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in self.spine.iter().chain(self.legs.iter().map(|l| &l.pos)) {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        let m = 62.0 * self.s;
        (x0 - m, y0 - m, x1 - x0 + 2.0 * m, y1 - y0 + 2.0 * m)
    }

    /// Avatar quadrado (PNG) com a cabeça da iguana, para notificações e telas de login.
    pub fn render_icon(path: &std::path::Path, col: &Colors, size: i32, mood: &str) -> Result<(), String> {
        let mut g = Iguana::new(600.0, 600.0, 1.25, 3);
        g.sleeping = mood == "sleep";
        for _ in 0..60 {
            g.step(0.05, false, None);
        }
        if mood == "angry" {
            g.anger();
        }
        let (hx, hy) = g.head();
        let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).map_err(|e| e.to_string())?;
        let cr = Context::new(&surf).map_err(|e| e.to_string())?;
        let k = size as f64 / (150.0 * g.s);
        // fundo redondo escuro para o avatar aparecer em qualquer cor de notificação
        let bg = col.outline;
        cr.set_source_rgba(bg[0] as f64 / 255.0, bg[1] as f64 / 255.0, bg[2] as f64 / 255.0, 0.22);
        cr.arc(size as f64 / 2.0, size as f64 / 2.0, size as f64 / 2.0 - 1.0, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();
        cr.translate(size as f64 / 2.0 - hx * k, size as f64 / 2.0 - hy * k);
        cr.scale(k, k);
        g.draw(&cr, col);
        g.draw_zzz(&cr, col);
        drop(cr);
        let mut f = std::fs::File::create(path).map_err(|e| e.to_string())?;
        surf.write_to_png(&mut f).map_err(|e| e.to_string())
    }

    /// Retrato: a iguana INTEIRA enquadrada num quadrado (painel do launcher).
    pub fn render_portrait(path: &std::path::Path, col: &Colors, size: i32, mood: &str) -> Result<(), String> {
        let surf = Iguana::portrait_surface(col, size, mood)?;
        let mut f = std::fs::File::create(path).map_err(|e| e.to_string())?;
        surf.write_to_png(&mut f).map_err(|e| e.to_string())
    }

    /// O mesmo retrato, em memória (superfície ARGB32): usado pelo `nori fetch` como sprite.
    pub fn portrait_surface(col: &Colors, size: i32, mood: &str) -> Result<cairo::ImageSurface, String> {
        let mut g = Iguana::new(600.0, 600.0, 1.25, 3);
        g.sleeping = mood == "sleep";
        for _ in 0..60 {
            g.step(0.05, false, None);
        }
        if mood == "angry" {
            g.anger();
        }
        let (bx, by, bw, bh) = g.bbox();
        let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).map_err(|e| e.to_string())?;
        let cr = Context::new(&surf).map_err(|e| e.to_string())?;
        let k = size as f64 * 0.94 / bw.max(bh);
        cr.translate(size as f64 / 2.0 - (bx + bw / 2.0) * k, size as f64 / 2.0 - (by + bh / 2.0) * k);
        cr.scale(k, k);
        g.draw(&cr, col);
        g.draw_zzz(&cr, col);
        drop(cr);
        Ok(surf)
    }

    pub fn head(&self) -> (f64, f64) {
        (self.spine[0].0, self.spine[0].1)
    }

    // ───────────────────────── desenho ─────────────────────────
    pub fn draw(&self, cr: &Context, col: &Colors) {
        let p = Paint::new(cr);
        let s = self.s;
        let sp = &self.spine;
        let n = sp.len();
        for i in 1..n {
            let r = body_radius(i as f64 / (n - 1) as f64) * s;
            p.circle(sp[i] + V(5.0 * s, 10.0 * s), r * 0.94, col.ground);
        }
        for (i, leg) in self.legs.iter().enumerate() {
            let idx = [3, 3, 9, 9][i];
            let fwd = (sp[idx - 1] - sp[idx]).fwd_or_x();
            let rgt = V(-fwd.1, fwd.0);
            self.draw_leg(&p, col, sp[idx] + rgt * (leg.side * 5.2 * s), leg);
        }
        for i in (1..n).rev() {
            let t = i as f64 / (n - 1) as f64;
            let r = body_radius(t) * s + 1.7 * s;
            let d = (sp[i - 1] - sp[i]).norm0();
            let ls = if t > 0.52 { 0.84 } else { 0.96 };
            p.ellipse(sp[i], r * 1.06, r * ls, d.1.atan2(d.0), col.outline, None);
        }
        for i in (1..n).rev() {
            let t = i as f64 / (n - 1) as f64;
            let r = body_radius(t) * s;
            let d = (sp[i - 1] - sp[i]).norm0();
            let perp = V(-d.1, d.0);
            let a = d.1.atan2(d.0);
            let ls = if t > 0.52 { 0.82 } else { 0.95 };
            p.ellipse(sp[i] + V(0.0, 1.4 * s), r * 1.02, r * ls, a, col.shadow, None);
            p.ellipse(sp[i], r * 0.98, r * ls * 0.94, a, col.main, None);
            if t > 0.50 && i % 2 == 0 {
                p.ellipse(sp[i], r * 0.52, r * ls * 0.78, a, col.stripe, None);
            }
            if (0.16..=0.65).contains(&t) {
                for sd in [-1.0, 1.0] {
                    p.circle(sp[i] + perp * (sd * r * 0.52), 1.35 * s, col.scale);
                }
            }
        }
        for i in (1..n - 1).rev() {
            let t = i as f64 / (n - 1) as f64;
            if t > 0.06 && t < 0.88 {
                let d = (sp[i - 1] - sp[i]).norm0();
                let perp = V(-d.1, d.0);
                let hf = if t < 0.25 { (t / 0.25) * 0.35 + 0.65 } else { 1.0 - (t - 0.25) / 0.65 };
                let sh = (hf * 7.8).max(2.2) * s;
                let bh = (hf * 2.7).max(1.4) * s;
                let (p1, p2) = (sp[i] + d * bh, sp[i] - d * bh);
                let ctrl = sp[i] + perp * (sh * 0.65);
                let tip = sp[i] + perp * sh - d * (1.6 * s);
                let mut pts = vec![p1];
                pts.extend((1..=5).map(|k| quad(p1, ctrl, tip, k as f64 / 5.0)));
                pts.push(p2);
                p.polygon(&pts, col.crest, Some((col.outline, 1.1 * s)));
            }
        }
        self.draw_head(&p, col, sp[0], sp[1]);
    }

    /// "Zzz" da iguana dormindo. Fica num passo à parte porque deve aparecer POR CIMA da interface (avatar, textos).
    pub fn draw_zzz(&self, cr: &Context, col: &Colors) {
        let p = Paint::new(cr);
        let s = self.s;
        let head = self.spine[0];
        if !self.sleeping {
            return;
        }
        {
            for k in 0..3 {
                let ph = (self.t * 0.45 + k as f64 / 3.0).fract();
                let sz = (3.5 + 4.5 * ph) * s;
                let (zx, zy) = (head.0 + (14.0 + 12.0 * ph) * s, head.1 - (16.0 + 34.0 * ph) * s);
                let a = ((1.0 - ph) * 230.0) as u8;
                let pts = [V(zx - sz, zy - sz), V(zx + sz, zy - sz), V(zx - sz, zy + sz), V(zx + sz, zy + sz)];
                // contorno escuro por baixo e traço claro por cima: aparece em fundo claro e escuro
                p.polyline(&pts, [0, 0, 0, a / 2], 4.2 * s);
                p.polyline(&pts, [col.crest[0], col.crest[1], col.crest[2], a], 2.2 * s);
            }
        }
    }

    fn draw_leg(&self, p: &Paint, col: &Colors, anchor: V, leg: &Leg) {
        let s = self.s;
        let (side, front, prog) = (leg.side, leg.front, leg.prog);
        let diff = leg.pos - anchor;
        let ss = if prog < 1.0 { (prog * PI).sin() } else { 0.0 };
        let l1 = if front { 13.8 } else { 15.2 } * s;
        let l2 = if front { 14.8 } else { 16.2 } * s;
        let reach = (l1 + l2) * 0.93;
        let raw = diff.len();
        let dist = raw.clamp(6.5 * s, reach);
        let d = if raw > 1e-3 { V(diff.0 / raw, diff.1 / raw) } else { V(1.0, 0.0) };
        let cfoot = anchor + d * dist;
        let vfoot = V(cfoot.0, cfoot.1 - ss * 4.8 * s);
        let bend = if front { -side } else { side * 0.88 };
        let cosa = ((l1 * l1 + dist * dist - l2 * l2) / (2.0 * l1 * dist)).clamp(-1.0, 1.0);
        let ja = d.1.atan2(d.0) + bend * cosa.acos() + ss * 0.22 * bend;
        let jl = ss * 5.8 * s;
        let joint = V(anchor.0 + ja.cos() * l1, anchor.1 + ja.sin() * l1 - jl);
        let shw = if front { 9.5 } else { 10.8 } * s;
        let ow = if front { 10.6 } else { 12.0 } * s;
        let uw = if front { 8.2 } else { 9.6 } * s;
        let lw = if front { 6.8 } else { 7.6 } * s;
        let off = V(4.0 * s, 7.0 * s + jl * 0.6);
        p.capsule(anchor + V(3.0 * s, 6.0 * s), joint + off, shw, col.limb);
        p.capsule(joint + off, cfoot + V(4.0 * s, 7.0 * s), shw, col.limb);
        p.capsule(anchor, joint, ow, col.outline);
        p.capsule(joint, vfoot, ow, col.outline);
        p.capsule(anchor, joint, uw, col.shadow);
        p.capsule(joint, vfoot, lw, col.main);
        p.circle(joint, if front { 3.8 } else { 4.4 } * s, col.shadow);
        let la = (vfoot.1 - joint.1).atan2(vfoot.0 - joint.0);
        let fa = la * 0.45 + leg.ang * 0.55;
        let fd = V(fa.cos(), fa.sin());
        let spread = 1.0 + ss * 0.22;
        for (ang, ln) in [(-0.82 * side * spread, 5.2), (-0.40 * side * spread, 6.8), (0.02 * side, 7.8), (0.42 * side * spread, 6.6), (0.80 * side * spread, 4.8)] {
            let (sn, cs) = ang.sin_cos();
            let td = V(fd.0 * cs - fd.1 * sn, fd.0 * sn + fd.1 * cs);
            let (t0, t1) = (vfoot + td * (2.2 * s), vfoot + td * ((2.2 + ln) * s));
            p.capsule(t0, t1, 3.0 * s, col.outline);
            p.capsule(t0, t1, 1.8 * s, col.pink);
            p.circle(t1 + td * (1.3 * s), 0.9 * s, col.crest);
        }
        p.ellipse(vfoot + fd * (1.5 * s), 4.6 * s, 3.6 * s, fa, col.pink, Some((col.outline, 1.3 * s)));
    }

    fn draw_head(&self, p: &Paint, col: &Colors, head: V, neck: V) {
        let s = self.s;
        let fwd = (head - neck).fwd_or_x();
        let right = V(-fwd.1, fwd.0);
        let ang = fwd.1.atan2(fwd.0);
        let w = |lx: f64, ly: f64| head + fwd * (lx * s) + right * (ly * s);
        p.ellipse(head + V(5.0 * s, 10.0 * s) + fwd * (3.0 * s), 21.0 * s, 15.5 * s, ang, col.ground, None);
        let mut pts = Vec::with_capacity(60);
        let (p0, p1, p2, p3, p4, p5) = (w(-13.0, -12.5), w(9.0, -13.0), w(23.2, -3.5), w(23.2, 3.5), w(9.0, 13.0), w(-13.0, 12.5));
        sample_cubic(&mut pts, p0, w(-6.0, -17.5), w(4.0, -16.5), p1, 10);
        sample_cubic(&mut pts, p1, w(14.0, -11.5), w(21.5, -9.5), p2, 10);
        sample_quad(&mut pts, p2, w(24.2, 0.0), p3, 6);
        sample_cubic(&mut pts, p3, w(21.5, 9.5), w(14.0, 11.5), p4, 10);
        sample_cubic(&mut pts, p4, w(4.0, 16.5), w(-6.0, 17.5), p5, 10);
        sample_quad(&mut pts, p5, w(-16.5, 0.0), p0, 8);
        p.polygon(&pts, col.main, None);
        for sd in [-1.0, 1.0] {
            p.ellipse(w(-2.0, sd * 11.8), 14.5 * s, 4.2 * s, ang - sd * 0.15, col.shadow, None);
        }
        for sd in [-1.0, 1.0] {
            let (m0, mc, m1) = (w(23.2, 0.0), w(17.0, sd * 2.2), w(11.0, sd * 4.5));
            let line: Vec<V> = (0..=8).map(|k| quad(m0, mc, m1, k as f64 / 8.0)).collect();
            p.polyline(&line, col.mouth, 1.1 * s);
        }
        p.closed_line(&pts, col.outline, 1.8 * s);
        for sd in [-1.0, 1.0] {
            p.ellipse(w(-7.5, sd * 12.2), 3.0 * s, 2.1 * s, ang + sd * 0.25, col.shadow, Some((col.outline, 1.0 * s)));
        }
        for (tx, ty, tr) in [(4.5, 0.0, 2.3), (1.5, -4.2, 2.0), (1.5, 4.2, 2.0), (-2.2, -2.5, 1.8), (-2.2, 2.5, 1.8), (-5.5, 0.0, 1.9)] {
            let c = w(tx, ty);
            p.circle(c, tr * s, col.crest);
            p.circle_stroke(c, tr * s, col.outline, 1.0 * s);
            p.circle(w(tx + 0.4, ty), tr * 0.35 * s, col.shadow);
        }
        for sd in [-1.0, 1.0] {
            p.ellipse(w(19.2, sd * 4.3), 1.6 * s, 1.1 * s, ang + sd * 0.2, col.pink, None);
        }
        let blush_a = if self.angry > 0.0 { 200 } else if self.happy > 0.0 { 158 } else { 87 };
        let tint = if self.angry > 0.0 { col.iris } else { col.pink };
        let blush = [tint[0], tint[1], tint[2], blush_a];
        for sd in [-1.0, 1.0] {
            p.ellipse(w(1.5, sd * 12.0), 4.2 * s, 2.6 * s, ang, blush, None);
        }
        let blink = (self.t * 0.85).sin() > 0.985 || self.happy > 0.0 || self.sleeping;
        let narrow = if self.angry > 0.0 { 0.55 } else { 1.0 };
        for sd in [-1.0, 1.0] {
            let (ex, ey) = (8.2, sd * 11.2);
            let ep = w(ex, ey);
            let er = ang + sd * 0.18;
            p.ellipse(ep, 5.6 * s, 4.3 * s, er, col.shadow, Some((col.outline, 1.2 * s)));
            if blink {
                let (b0, bc, b1) = (w(ex - 3.4, ey), w(ex, ey + sd * 2.4), w(ex + 3.4, ey));
                let line: Vec<V> = (0..=8).map(|k| quad(b0, bc, b1, k as f64 / 8.0)).collect();
                p.polyline(&line, col.outline, 1.7 * s);
            } else {
                p.ellipse(ep, 4.5 * s, 3.4 * s * narrow, er, col.iris, None);
                p.ellipse(w(ex + 0.6, ey), 1.9 * s, 2.3 * s * narrow, er, col.pupil, None);
                p.circle(w(ex + 1.6, ey - sd * 1.1), 1.5 * s, col.white);
            }
            if self.angry > 0.0 {
                // sobrancelha: o lado de fora fica mais para trás e o de dentro mais para a frente (cara de brava)
                p.capsule(w(ex - 3.6, ey + sd * 3.4), w(ex + 3.4, ey - sd * 1.6), 2.0 * s, col.pupil);
            }
        }
    }
}

/// Equivalentes do `egui::Painter` sobre o cairo.
struct Paint<'a> {
    cr: &'a Context,
}

impl<'a> Paint<'a> {
    fn new(cr: &'a Context) -> Self {
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        Self { cr }
    }
    fn c(&self, c: Rgba) {
        self.cr.set_source_rgba(c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0, c[3] as f64 / 255.0);
    }
    fn circle(&self, c: V, r: f64, col: Rgba) {
        self.cr.new_path();
        self.cr.arc(c.0, c.1, r.max(0.1), 0.0, TAU);
        self.c(col);
        let _ = self.cr.fill();
    }
    fn circle_stroke(&self, c: V, r: f64, col: Rgba, w: f64) {
        self.cr.new_path();
        self.cr.arc(c.0, c.1, r.max(0.1), 0.0, TAU);
        self.c(col);
        self.cr.set_line_width(w);
        let _ = self.cr.stroke();
    }
    fn capsule(&self, a: V, b: V, w: f64, col: Rgba) {
        self.cr.new_path();
        self.cr.move_to(a.0, a.1);
        self.cr.line_to(b.0, b.1);
        self.c(col);
        self.cr.set_line_width(w);
        let _ = self.cr.stroke();
    }
    fn path(&self, pts: &[V], close: bool) {
        self.cr.new_path();
        self.cr.move_to(pts[0].0, pts[0].1);
        for q in &pts[1..] {
            self.cr.line_to(q.0, q.1);
        }
        if close {
            self.cr.close_path();
        }
    }
    fn polygon(&self, pts: &[V], fill: Rgba, stroke: Option<(Rgba, f64)>) {
        self.path(pts, true);
        self.c(fill);
        match stroke {
            Some((sc, sw)) => {
                let _ = self.cr.fill_preserve();
                self.c(sc);
                self.cr.set_line_width(sw);
                let _ = self.cr.stroke();
            }
            None => {
                let _ = self.cr.fill();
            }
        }
    }
    fn closed_line(&self, pts: &[V], col: Rgba, w: f64) {
        self.path(pts, true);
        self.c(col);
        self.cr.set_line_width(w);
        let _ = self.cr.stroke();
    }
    fn polyline(&self, pts: &[V], col: Rgba, w: f64) {
        self.path(pts, false);
        self.c(col);
        self.cr.set_line_width(w);
        let _ = self.cr.stroke();
    }
    fn ellipse(&self, c: V, rx: f64, ry: f64, angle: f64, fill: Rgba, stroke: Option<(Rgba, f64)>) {
        let cr = self.cr;
        let m = cr.matrix();
        cr.translate(c.0, c.1);
        cr.rotate(angle);
        cr.scale(rx.max(0.1), ry.max(0.1));
        cr.new_path();
        cr.arc(0.0, 0.0, 1.0, 0.0, TAU);
        cr.set_matrix(m); // o caminho já foi construído em coordenadas de tela
        self.c(fill);
        match stroke {
            Some((sc, sw)) => {
                let _ = cr.fill_preserve();
                self.c(sc);
                cr.set_line_width(sw);
                let _ = cr.stroke();
            }
            None => {
                let _ = cr.fill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passeia_sem_sair_da_tela_nem_explodir() {
        let (w, h) = (1920.0, 1080.0);
        let mut g = Iguana::new(w, h, 1.25, 42);
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for _ in 0..12000 {
            g.step(0.05, false, None);
            let (x, y) = g.head();
            assert!(x.is_finite() && y.is_finite());
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
        assert!(x0 > -80.0 && y0 > -80.0 && x1 < w + 80.0 && y1 < h + 80.0, "saiu da tela: {x0},{y0} {x1},{y1}");
        assert!(x1 - x0 > 300.0, "quase não andou");
    }

    #[test]
    fn corpo_mantem_o_comprimento_dos_segmentos() {
        let mut g = Iguana::new(1920.0, 1080.0, 1.25, 7);
        for _ in 0..600 {
            g.step(0.05, false, None);
        }
        let want = BASE_SEGMENT_DIST * 1.25;
        for i in 1..g.spine.len() {
            let d = (g.spine[i] - g.spine[i - 1]).len();
            assert!((d - want).abs() < 0.01, "segmento {i}: {d} != {want}");
        }
    }

    #[test]
    fn vai_espiar_embaixo_do_campo_de_senha_ao_digitar() {
        let mut g = Iguana::new(1920.0, 1080.0, 1.25, 3);
        let pill = (770.0, 700.0, 380.0, 58.0);
        for _ in 0..1200 {
            g.step(0.05, true, Some(pill));
        }
        let (x, y) = g.head();
        assert!((x - 960.0).abs() < 60.0, "x={x}");
        assert!((y - (pill.1 + pill.3 + 55.0)).abs() < 25.0, "y={y}");
    }

    #[test]
    fn bbox_contem_a_cabeca_e_o_desenho_roda() {
        let mut g = Iguana::new(800.0, 600.0, 1.25, 9);
        for _ in 0..200 {
            g.step(0.05, false, None);
        }
        let (bx, by, bw, bh) = g.bbox();
        let (hx, hy) = g.head();
        assert!(hx > bx && hx < bx + bw && hy > by && hy < by + bh);
        let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, 800, 600).unwrap();
        let cr = Context::new(&surf).unwrap();
        g.draw(&cr, &Colors::albina());
        let get = |_: &str| Some("#336699".to_string());
        g.draw(&cr, &Colors::tema(&get));
    }

    #[test]
    fn hex_invalido_nao_quebra() {
        assert_eq!(hex("#ff8000"), [255, 128, 0]);
        assert_eq!(hex("zz"), [128, 128, 128]);
    }

    #[test]
    fn dormindo_nao_anda_e_acordar_volta_a_andar() {
        let mut g = Iguana::new(1920.0, 1080.0, 1.25, 11);
        for _ in 0..40 {
            g.step(0.05, false, None);
        }
        g.sleeping = true;
        for _ in 0..40 {
            g.step(0.05, false, None); // deixa a velocidade zerar
        }
        let parada = g.head();
        for _ in 0..200 {
            g.step(0.05, false, None);
        }
        let (x, y) = g.head();
        assert!(((x - parada.0).powi(2) + (y - parada.1).powi(2)).sqrt() < 2.0, "andou dormindo");
        g.sleeping = false;
        for _ in 0..400 {
            g.step(0.05, false, None);
        }
        let (x2, y2) = g.head();
        assert!(((x2 - parada.0).powi(2) + (y2 - parada.1).powi(2)).sqrt() > 30.0, "não acordou");
    }

    #[test]
    fn brava_passa_e_acorda_quem_dormia() {
        let mut g = Iguana::new(800.0, 600.0, 1.25, 5);
        g.sleeping = true;
        g.anger();
        assert!(g.is_angry() && !g.sleeping);
        for _ in 0..60 {
            g.step(0.05, false, None);
        }
        assert!(!g.is_angry(), "a bravura deveria passar em ~2,6 s");
        let surf = cairo::ImageSurface::create(cairo::Format::ARgb32, 800, 600).unwrap();
        let cr = Context::new(&surf).unwrap();
        g.anger();
        g.draw(&cr, &Colors::albina());
        g.angry = 0.0;
        g.sleeping = true;
        g.draw(&cr, &Colors::albina());
    }
}
