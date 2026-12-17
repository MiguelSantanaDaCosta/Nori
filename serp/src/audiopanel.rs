// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Painel de áudio (botão direito no volume da barra, `serp audio panel`): medidor circular de volume, mudo/±5 %, o dispositivo de
//! saída e um EQUALIZADOR de 10 bandas de verdade (ver eq.rs) com espectro ao vivo atrás dos controles.
//!
//! Mouse: arraste o anel para o volume; arraste cada fader do EQ (−12 a +12 dB); clique numa predefinição; role sobre o anel.
//! Teclado: M muda · ↑/↓ volume · E liga/desliga o EQ · Esc fecha.
use crate::eq;
use crate::lockui::{Anchor, Rgb, kb_names, layout, rrect, text_at};
use crate::{config::Settings, palette};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

const W: f64 = 780.0;
const H: f64 = 468.0;
const ICONS: &str = "Symbols Nerd Font Mono";
// coluna do medidor
const DIAL_C: (f64, f64) = (136.0, 182.0);
const DIAL_R: f64 = 74.0;
const BTN_Y: f64 = 292.0;
// coluna do EQ
const EQ_X: f64 = 296.0;
const EQ_W: f64 = W - EQ_X - 22.0;
const FAD_TOP: f64 = 118.0;
const FAD_BOT: f64 = 352.0;
const BOX_Y: f64 = 96.0;
const BOX_H: f64 = 300.0;

enum Ev {
    Audio { vol: u32, muted: bool, device: String, eq_on: bool },
    Msg(String),
    /// o Aplicar terminou: ganhos e predefinição que foram para o PipeWire
    Applied([f32; 10], String),
}

// ───────────────────────── espectro (FFT própria, sem dependências) ─────────────────────────
/// FFT radix-2 no lugar (o tamanho precisa ser potência de 2).
pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f32::consts::TAU / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (ur, ui) = (re[i + k], im[i + k]);
                let (vr, vi) = (re[i + k + len / 2] * cr - im[i + k + len / 2] * ci, re[i + k + len / 2] * ci + im[i + k + len / 2] * cr);
                re[i + k] = ur + vr;
                im[i + k] = ui + vi;
                re[i + k + len / 2] = ur - vr;
                im[i + k + len / 2] = ui - vi;
                let t = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = t;
            }
        }
        len <<= 1;
    }
}

/// Faixa de bins de cada banda (limites no meio geométrico entre as frequências centrais).
pub fn band_bins(n: usize, rate: f32) -> Vec<(usize, usize)> {
    let bw = rate / n as f32;
    let f = eq::FREQS;
    (0..10)
        .map(|i| {
            let lo = if i == 0 { 22.0 } else { (f[i - 1] * f[i]).sqrt() };
            let hi = if i == 9 { (rate / 2.0).min(20000.0) } else { (f[i] * f[i + 1]).sqrt() };
            let a = ((lo / bw).floor() as usize).max(1);
            let b = ((hi / bw).ceil() as usize).clamp(a + 1, n / 2);
            (a, b)
        })
        .collect()
}

/// Nível (0 a 1) de uma amplitude em escala de -70 dB a 0 dB.
pub fn level(amp: f32) -> f32 {
    ((20.0 * (amp + 1e-7).log10() + 70.0) / 70.0).clamp(0.0, 1.0)
}

pub(crate) fn spawn_spectrum(shared: Arc<Mutex<[f32; 10]>>, live: Arc<AtomicBool>, stop: Arc<AtomicBool>, child_pid: Arc<Mutex<Option<u32>>>) {
    std::thread::spawn(move || {
        const N: usize = 4096;
        const HOP: usize = 1024;
        let rate = 48000.0f32;
        let hann: Vec<f32> = (0..N).map(|i| 0.5 * (1.0 - (std::f32::consts::TAU * i as f32 / (N - 1) as f32).cos())).collect();
        let bins = band_bins(N, rate);
        // o sink padrão é o EQ (ou o dispositivo): o `monitor` dele traz o que está tocando
        let spawn = || {
            Command::new("pw-cat")
                .args(["--record", "--raw", "--rate=48000", "--channels=1", "--format=s16", "-P", "{ stream.capture.sink=true }", "-"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .stdin(Stdio::null())
                .spawn()
                .or_else(|_| Command::new("parec").args(["--raw", "--rate=48000", "--channels=1", "--format=s16le", "--device=@DEFAULT_MONITOR@"]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null()).spawn())
        };
        let Ok(mut child) = spawn() else { return };
        if let Ok(mut g) = child_pid.lock() {
            *g = Some(child.id());
        }
        let Some(mut out) = child.stdout.take() else { return };
        let mut ring = vec![0.0f32; N];
        let mut raw = vec![0u8; HOP * 2];
        let (mut re, mut im) = (vec![0.0f32; N], vec![0.0f32; N]);
        while !stop.load(Ordering::Relaxed) && out.read_exact(&mut raw).is_ok() {
            live.store(true, Ordering::Relaxed);
            ring.copy_within(HOP.., 0);
            for k in 0..HOP {
                ring[N - HOP + k] = i16::from_le_bytes([raw[k * 2], raw[k * 2 + 1]]) as f32 / 32768.0;
            }
            for i in 0..N {
                re[i] = ring[i] * hann[i];
                im[i] = 0.0;
            }
            fft(&mut re, &mut im);
            let mut next = [0.0f32; 10];
            for (b, (a, z)) in bins.iter().enumerate() {
                let peak = (*a..*z).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).fold(0.0f32, f32::max);
                next[b] = level(peak / (N as f32 / 4.0));
            }
            if let Ok(mut g) = shared.lock() {
                for i in 0..10 {
                    g[i] = g[i] * 0.4 + next[i] * 0.6;
                }
            }
        }
        live.store(false, Ordering::Relaxed);
        let _ = child.kill();
        let _ = child.wait();
    });
}

// ───────────────────────── janela ─────────────────────────
struct Pal {
    bg: Rgb,
    surface: Rgb,
    surface_hi: Rgb,
    text: Rgb,
    subtext: Rgb,
    primary: Rgb,
    secondary: Rgb,
    tertiary: Rgb,
    on_primary: Rgb,
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// primário -> secundário -> terciário
fn ramp(p: &Pal, t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { mix(p.primary, p.secondary, t * 2.0) } else { mix(p.secondary, p.tertiary, (t - 0.5) * 2.0) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Dial,
    Minus,
    Mute,
    Plus,
    EqSwitch,
    Preset(usize),
    Fader(usize),
    Apply,
    Undo,
}

struct App {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    frame: ImageSurface,
    pal: Pal,
    font: String,
    vol: u32,
    muted: bool,
    device: String,
    eq_on: bool,
    gains: [f32; 10],
    preset: String,
    /// o que o PipeWire já está usando; `gains`/`preset` são o rascunho na tela (só vai para o som no Aplicar)
    applied: [f32; 10],
    applied_preset: String,
    applying: bool,
    bars: [f32; 10],
    raw: Arc<Mutex<[f32; 10]>>,
    live: Arc<AtomicBool>,
    msg: Option<(String, Instant)>,
    drag: Option<Hit>,
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    /// fila do trabalhador que aplica o volume (só o valor mais recente importa)
    vol_tx: Sender<u32>,
    xstate: xkb::State,
    hover: Option<Hit>,
    t0: Instant,
    quit: bool,
    /// precisa redesenhar e enviar a janela inteira
    dirty: bool,
    /// só o espectro mudou (envia só o quadro do EQ)
    anim: bool,
}

fn fader_x(i: usize) -> f64 {
    let x0 = EQ_X + 40.0;
    let cw = (EQ_W - 40.0) / 10.0;
    x0 + cw * (i as f64 + 0.5)
}

fn gain_y(g: f32) -> f64 {
    FAD_BOT - (g as f64 + 12.0) / 24.0 * (FAD_BOT - FAD_TOP)
}

fn y_gain(y: f64) -> f32 {
    ((FAD_BOT - y) / (FAD_BOT - FAD_TOP) * 24.0 - 12.0).clamp(-12.0, 12.0) as f32
}

/// Botões Aplicar / Desfazer, abaixo do quadro do EQ.
fn apply_rect() -> (f64, f64, f64, f64) {
    (W - 22.0 - 124.0, BOX_Y + BOX_H + 10.0, 124.0, 30.0)
}
fn undo_rect() -> (f64, f64, f64, f64) {
    (W - 22.0 - 124.0 - 8.0 - 104.0, BOX_Y + BOX_H + 10.0, 104.0, 30.0)
}
fn inside(r: (f64, f64, f64, f64), x: f64, y: f64) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

fn preset_rect(i: usize) -> (f64, f64, f64, f64) {
    let n = eq::PRESETS.len() as f64;
    let cw = (EQ_W - 6.0 * (n - 1.0)) / n;
    (EQ_X + i as f64 * (cw + 6.0), 54.0, cw, 28.0)
}

impl App {
    fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        let (dx, dy) = (x - DIAL_C.0, y - DIAL_C.1);
        let d = (dx * dx + dy * dy).sqrt();
        if (DIAL_R - 24.0..=DIAL_R + 18.0).contains(&d) {
            return Some(Hit::Dial);
        }
        if (BTN_Y..=BTN_Y + 34.0).contains(&y) {
            for (i, h) in [Hit::Minus, Hit::Mute, Hit::Plus].into_iter().enumerate() {
                let bx = 24.0 + i as f64 * 82.0;
                if x >= bx && x <= bx + 74.0 {
                    return Some(h);
                }
            }
        }
        if inside(apply_rect(), x, y) {
            return Some(Hit::Apply);
        }
        if inside(undo_rect(), x, y) {
            return Some(Hit::Undo);
        }
        if (18.0..=48.0).contains(&y) && x >= W - 22.0 - 118.0 && x <= W - 22.0 {
            return Some(Hit::EqSwitch);
        }
        for i in 0..eq::PRESETS.len() {
            let (rx, ry, rw, rh) = preset_rect(i);
            if x >= rx && x <= rx + rw && y >= ry && y <= ry + rh {
                return Some(Hit::Preset(i));
            }
        }
        if (FAD_TOP - 14.0..=FAD_BOT + 14.0).contains(&y) {
            for i in 0..10 {
                if (x - fader_x(i)).abs() < 17.0 {
                    return Some(Hit::Fader(i));
                }
            }
        }
        None
    }

    fn say(&mut self, s: impl Into<String>) {
        self.msg = Some((s.into(), Instant::now()));
        self.dirty = true;
    }

    fn set_volume(&mut self, v: i32) {
        let v = v.clamp(0, 100) as u32;
        if v == self.vol && !self.muted {
            return;
        }
        self.vol = v;
        self.muted = false;
        self.dirty = true;
        let _ = self.vol_tx.send(v);
    }

    fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.dirty = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if let Ok(b) = crate::audio::detect() {
                let _ = crate::audio::toggle(b);
            }
            std::thread::sleep(Duration::from_millis(250));
            let _ = tx.send(read_audio());
        });
    }

    fn toggle_eq(&mut self) {
        self.eq_on = !self.eq_on;
        self.say(if self.eq_on { "Ligando o equalizador…" } else { "Desligando o equalizador…" });
        let tx = self.tx.clone();
        let want = self.eq_on;
        std::thread::spawn(move || {
            let r = if want { eq::start() } else { eq::stop() };
            if let Err(e) = r {
                let _ = tx.send(Ev::Msg(format!("EQ: {e:#}").chars().take(70).collect()));
            }
            let _ = tx.send(read_audio());
        });
    }

    /// Há mudanças no rascunho que ainda não foram para o som?
    fn pending(&self) -> bool {
        self.gains != self.applied || self.preset != self.applied_preset
    }

    // Arrastar, rolar e escolher predefinição só mudam o rascunho na tela (instantâneo).
    // O PipeWire só é tocado no Aplicar, numa thread, para a janela nunca travar.
    fn set_preset(&mut self, i: usize) {
        let (id, _, g) = eq::PRESETS[i];
        self.gains = g;
        self.preset = id.into();
        self.dirty = true;
    }

    fn set_gain(&mut self, band: usize, y: f64) {
        let g = (y_gain(y) * 2.0).round() / 2.0; // passos de 0,5 dB
        if g != self.gains[band] {
            self.gains[band] = g;
            self.preset.clear();
            self.dirty = true;
        }
    }

    fn apply_eq(&mut self) {
        if self.applying || !self.pending() {
            return;
        }
        self.applying = true;
        self.dirty = true;
        let (g, p) = (self.gains, self.preset.clone());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            eq::set_gains(g, &p);
            let _ = tx.send(Ev::Applied(g, p));
        });
    }

    fn undo_eq(&mut self) {
        if self.pending() {
            self.gains = self.applied;
            self.preset = self.applied_preset.clone();
            self.dirty = true;
        }
    }

    fn dial_to(&mut self, x: f64, y: f64) {
        let mut a = (y - DIAL_C.1).atan2(x - DIAL_C.0) + std::f64::consts::FRAC_PI_2;
        if a < 0.0 {
            a += std::f64::consts::TAU;
        }
        // o anel vai de 0 a 100 % em volta; perto do topo gruda nos extremos
        let pct = (a / std::f64::consts::TAU * 100.0).round() as i32;
        self.set_volume(if pct <= 1 && self.vol > 50 { 100 } else if pct >= 99 && self.vol < 50 { 0 } else { pct });
    }

    fn key(&mut self, kc: u32) {
        use xkbcommon::xkb::keysyms as k;
        let code = xkb::Keycode::new(kc);
        let sym = self.xstate.key_get_one_sym(code).raw();
        let utf8 = self.xstate.key_get_utf8(code);
        self.xstate.update_key(code, xkb::KeyDirection::Down);
        match sym {
            k::KEY_Escape => self.quit = true,
            k::KEY_Return | k::KEY_KP_Enter => self.apply_eq(),
            k::KEY_Up => self.set_volume(self.vol as i32 + 5),
            k::KEY_Down => self.set_volume(self.vol as i32 - 5),
            _ => match utf8.as_str() {
                "m" | "M" => self.toggle_mute(),
                "e" | "E" => self.toggle_eq(),
                "z" | "Z" => self.undo_eq(),
                _ => {}
            },
        }
    }

    fn draw(&mut self) {
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        col(p.bg);
        let _ = cr.paint();
        // ── coluna esquerda: saída e volume
        text_at(&cr, "Saída", &font, 24.0, 20.0, 17.0, p.text, 1.0, true, Anchor::Left, false);
        let dev = {
            let max = 232.0;
            let mut t = self.device.clone();
            while t.chars().count() > 4 && layout(&cr, &t, &font, 12.0, false).pixel_size().0 as f64 > max {
                t = t.chars().take(t.chars().count() - 2).collect::<String>() + "…";
            }
            t
        };
        text_at(&cr, if dev.is_empty() { "—" } else { &dev }, &font, 24.0, 46.0, 12.0, p.subtext, 1.0, false, Anchor::Left, false);
        let (cx, cy) = DIAL_C;
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_width(14.0);
        col(p.surface_hi);
        cr.new_path();
        cr.arc(cx, cy, DIAL_R, 0.0, std::f64::consts::TAU);
        let _ = cr.stroke();
        let frac = if self.muted { 0.0 } else { self.vol as f64 / 100.0 };
        let steps = 60;
        let start = -std::f64::consts::FRAC_PI_2;
        for s in 0..(steps as f64 * frac).round() as i32 {
            let (t0, t1) = (s as f64 / steps as f64, (s as f64 + 1.3) / steps as f64);
            col(ramp(p, t0));
            cr.new_path();
            cr.arc(cx, cy, DIAL_R, start + t0 * std::f64::consts::TAU, start + t1.min(1.0) * std::f64::consts::TAU);
            let _ = cr.stroke();
        }
        let icon = if self.muted { "󰝟" } else if self.vol < 40 { "󰖀" } else { "󰕾" };
        text_at(&cr, icon, ICONS, cx, cy - 36.0, 24.0, if self.muted { p.subtext } else { p.primary }, 1.0, false, Anchor::Center, false);
        text_at(&cr, &if self.muted { "MUDO".to_string() } else { format!("{}%", self.vol) }, &font, cx, cy - 12.0, 30.0, p.text, 1.0, true, Anchor::Center, false);
        for (i, (lbl, h)) in [("−5", Hit::Minus), (if self.muted { "ativar" } else { "mudo" }, Hit::Mute), ("+5", Hit::Plus)].into_iter().enumerate() {
            let bx = 24.0 + i as f64 * 82.0;
            rrect(&cr, bx, BTN_Y, 74.0, 34.0, 12.0);
            col(if self.hover == Some(h) { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            text_at(&cr, lbl, &font, bx + 37.0, BTN_Y + 8.0, 14.0, if h == Hit::Mute && self.muted { p.primary } else { p.text }, 1.0, true, Anchor::Center, false);
        }
        text_at(&cr, "arraste o anel · role para ajustar", &font, cx, BTN_Y + 52.0, 10.5, p.subtext, 0.8, false, Anchor::Center, false);

        // ── coluna direita: equalizador
        text_at(&cr, "Equalizador", &font, EQ_X, 20.0, 17.0, p.text, 1.0, true, Anchor::Left, false);
        rrect(&cr, W - 22.0 - 118.0, 18.0, 118.0, 30.0, 15.0);
        col(if self.eq_on { p.primary } else { p.surface_hi });
        let _ = cr.fill();
        text_at(&cr, if self.eq_on { "EQ ligado" } else { "EQ desligado" }, &font, W - 22.0 - 59.0, 25.0, 13.0, if self.eq_on { p.on_primary } else { p.subtext }, 1.0, true, Anchor::Center, false);
        for (i, (id, name, _)) in eq::PRESETS.iter().enumerate() {
            let (rx, ry, rw, rh) = preset_rect(i);
            let sel = self.preset == *id;
            rrect(&cr, rx, ry, rw, rh, 14.0);
            col(if sel { p.primary } else if self.hover == Some(Hit::Preset(i)) { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            text_at(&cr, name, &font, rx + rw / 2.0, ry + 6.0, 12.0, if sel { p.on_primary } else { p.subtext }, 1.0, sel, Anchor::Center, false);
        }
        rrect(&cr, EQ_X, BOX_Y, EQ_W, BOX_H, 16.0);
        col(p.surface);
        let _ = cr.fill();
        // linhas de referência
        let zero = gain_y(0.0);
        for (db, label) in [(12.0f32, "+12"), (0.0, "0"), (-12.0, "−12")] {
            let y = gain_y(db);
            cr.set_line_width(1.0);
            col(mix(p.surface, p.subtext, if db == 0.0 { 0.45 } else { 0.18 }));
            cr.move_to(EQ_X + 40.0, y);
            cr.line_to(EQ_X + EQ_W - 8.0, y);
            let _ = cr.stroke();
            text_at(&cr, label, &font, EQ_X + 30.0, y - 7.0, 10.0, p.subtext, 0.8, false, Anchor::Right, false);
        }
        let live = self.live.load(Ordering::Relaxed);
        let cw = (EQ_W - 40.0) / 10.0;
        for i in 0..10 {
            let x = fader_x(i);
            let c = ramp(p, i as f64 / 9.0);
            // espectro atrás (translúcido)
            let sh = self.bars[i] as f64 * (FAD_BOT - FAD_TOP);
            if sh > 3.0 {
                rrect(&cr, x - cw * 0.3, FAD_BOT - sh, cw * 0.6, sh, 4.0);
                cr.set_source_rgba(c[0], c[1], c[2], if live { 0.34 } else { 0.12 });
                let _ = cr.fill();
            }
            // trilho
            cr.new_path();
            cr.set_line_width(3.0);
            col(p.surface_hi);
            cr.move_to(x, FAD_TOP);
            cr.line_to(x, FAD_BOT);
            let _ = cr.stroke();
            // preenchimento do ganho (a partir de 0 dB)
            let ky = gain_y(self.gains[i]);
            let active = if self.eq_on { c } else { mix(c, p.subtext, 0.7) };
            cr.set_line_width(4.0);
            col(active);
            cr.move_to(x, zero);
            cr.line_to(x, ky);
            let _ = cr.stroke();
            let hot = self.hover == Some(Hit::Fader(i)) || self.drag == Some(Hit::Fader(i));
            cr.arc(x, ky, if hot { 8.0 } else { 6.5 }, 0.0, std::f64::consts::TAU);
            col(p.text);
            let _ = cr.fill_preserve();
            col(active);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
            text_at(&cr, eq::LABELS[i], &font, x, FAD_BOT + 18.0, 10.5, p.subtext, 1.0, false, Anchor::Center, false);
            if hot {
                text_at(&cr, &format!("{:+.1}", self.gains[i]), &font, x, (ky - 24.0).max(BOX_Y + 2.0), 11.0, p.text, 1.0, true, Anchor::Center, false);
            }
        }
        // botões Desfazer / Aplicar (o som só muda no Aplicar)
        let pend = self.pending();
        for (r, label, hit, enabled, main) in [(undo_rect(), "Desfazer", Hit::Undo, pend && !self.applying, false), (apply_rect(), if self.applying { "Aplicando…" } else { "Aplicar" }, Hit::Apply, pend && !self.applying, true)] {
            rrect(&cr, r.0, r.1, r.2, r.3, 15.0);
            let hov = enabled && self.hover == Some(hit);
            col(match (main, enabled) {
                (true, true) => if hov { mix(p.primary, p.text, 0.2) } else { p.primary },
                (false, true) => if hov { p.surface_hi } else { p.surface },
                _ => mix(p.bg, p.surface, 0.6),
            });
            let _ = cr.fill();
            let tc = match (main, enabled) {
                (true, true) => p.on_primary,
                (_, true) => p.text,
                _ => p.subtext,
            };
            text_at(&cr, label, &font, r.0 + r.2 / 2.0, r.1 + 7.0, 13.0, tc, if enabled || self.applying { 1.0 } else { 0.55 }, main && enabled, Anchor::Center, false);
        }
        // rodapé
        let msg_live = matches!(&self.msg, Some((_, t)) if t.elapsed() < Duration::from_secs(6));
        let foot = match &self.msg {
            Some((m, _)) if msg_live => m.clone(),
            _ if pend => "● alterações não aplicadas — Enter aplica, Z desfaz".to_string(),
            _ if self.eq_on => "O som passa pelo Nori Equalizer · desligue para voltar à saída original".to_string(),
            _ => "Ligue o EQ para ouvir os ajustes no som de todo o sistema".to_string(),
        };
        let fy = BOX_Y + BOX_H + 54.0;
        text_at(&cr, &foot, &font, EQ_X, fy, 11.0, if pend && !msg_live { p.primary } else { p.subtext }, 1.0, false, Anchor::Left, false);
    }

    /// Envia ao X só a faixa de linhas pedida (`y0..y1`): quando só o espectro anima, vai só o quadro do EQ (~65 % menos dados).
    fn present(&mut self, y0: usize, y1: usize) -> Result<()> {
        self.frame.flush();
        let stride = self.frame.stride() as usize;
        let data = self.frame.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
        let row = W as usize * 4;
        let per = (self.conn.maximum_request_bytes().saturating_sub(64) / row).max(1);
        let depth = self.conn.setup().roots[0].root_depth;
        let mut y = y0;
        while y < y1.min(H as usize) {
            let n = per.min(y1.min(H as usize) - y);
            let mut buf = Vec::with_capacity(n * row);
            for k in 0..n {
                buf.extend_from_slice(&data[(y + k) * stride..(y + k) * stride + row]);
            }
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.win, self.gc, W as u16, n as u16, 0, y as i16, 0, depth, &buf)?;
            y += n;
        }
        self.conn.flush()?;
        self.dirty = false;
        self.anim = false;
        Ok(())
    }
}

fn read_audio() -> Ev {
    if std::env::var_os("NORI_DEMO").is_some() {
        return Ev::Audio { vol: 64, muted: false, device: "Fones Nori BT-200".into(), eq_on: eq::load().enabled };
    }
    let (vol, muted) = crate::audio::detect().ok().and_then(|b| crate::audio::get_state(b).ok()).map(|s| (s.volume, s.muted)).unwrap_or((0, false));
    let def = eq::default_sink();
    // descrição do dispositivo REAL (se o EQ está ligado, o padrão é o sink virtual)
    let real = if def == eq::SINK { eq::load().prev_sink } else { def.clone() };
    let device = Command::new("pactl")
        .args(["-f", "json", "list", "sinks"])
        .stderr(Stdio::null())
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
        .and_then(|v| v.as_array().and_then(|a| a.iter().find(|s| s["name"] == real.as_str()).and_then(|s| s["description"].as_str().map(String::from))))
        .unwrap_or(real);
    Ev::Audio { vol, muted, device, eq_on: eq::chain_pid().is_some() && def == eq::SINK }
}

fn pid_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-audiopanel.pid")
}

/// Abre o painel; se já estiver aberto, fecha (o mesmo clique abre e fecha).
pub fn run() -> Result<()> {
    let s = Settings::load()?;
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if pid != std::process::id() as i32
            && std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false)
            && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("audio")).unwrap_or(false)
        {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            return Ok(());
        }
    }
    std::fs::write(pid_file(), std::process::id().to_string())?;
    let r = run_inner(&s);
    let _ = std::fs::remove_file(pid_file());
    r
}

fn run_inner(s: &Settings) -> Result<()> {
    let (conn, sn) = RustConnection::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let ptr = conn.query_pointer(root)?.reply()?;
    let (px0, py0) = (ptr.root_x as i32, ptr.root_y as i32);
    let (mut mx, mut my, mut mw, mut mh) = (0i32, 0i32, screen.width_in_pixels as i32, screen.height_in_pixels as i32);
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            if let Some(m) = r.monitors.iter().find(|m| px0 >= m.x as i32 && px0 < m.x as i32 + m.width as i32 && py0 >= m.y as i32 && py0 < m.y as i32 + m.height as i32).or(r.monitors.first()) {
                (mx, my, mw, mh) = (m.x as i32, m.y as i32, m.width as i32, m.height as i32);
            }
        }
    }
    let off = (s.bar.width + s.bar.margin) as i32 + 10;
    let clampx = |x: i32| x.clamp(mx + 8, mx + mw - W as i32 - 8);
    let clampy = |y: i32| y.clamp(my + 8, my + mh - H as i32 - 8);
    let (px, py) = match s.bar.position.as_str() {
        "left" => (mx + off, clampy(py0 - H as i32 / 2)),
        "right" => (mx + mw - W as i32 - off, clampy(py0 - H as i32 / 2)),
        "bottom" => (clampx(px0 - W as i32 / 2), my + mh - H as i32 - off),
        _ => (clampx(px0 - W as i32 / 2), my + off),
    };
    let (pal_map, _) = palette::resolve(s)?;
    let pal = Pal {
        bg: rgb(&pal_map, "bg", "#181825"),
        surface: rgb(&pal_map, "surface", "#313244"),
        surface_hi: rgb(&pal_map, "surface_hi", "#45475a"),
        text: rgb(&pal_map, "text", "#cdd6f4"),
        subtext: rgb(&pal_map, "subtext", "#a6adc8"),
        primary: rgb(&pal_map, "primary", "#cba6f7"),
        secondary: rgb(&pal_map, "secondary", "#89b4fa"),
        tertiary: rgb(&pal_map, "tertiary", "#a6e3a1"),
        on_primary: rgb(&pal_map, "on_primary", "#181825"),
    };
    let win = conn.generate_id()?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        root,
        px as i16,
        py as i16,
        W as u16,
        H as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
    )?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-audio\0SerpAudio\0")?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    conn.map_window(win)?;
    conn.flush()?;
    let mut got = false;
    let mut last = None;
    for _ in 0..100 {
        let st = conn.grab_keyboard(false, win, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?.reply()?.status;
        if st == GrabStatus::SUCCESS {
            got = true;
            break;
        }
        last = Some(st);
        std::thread::sleep(Duration::from_millis(20));
    }
    if !got {
        bail!("não consegui capturar o teclado ({last:?})");
    }
    let _ = conn.grab_pointer(true, win, EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, x11rb::NONE, x11rb::CURRENT_TIME)?.reply();
    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let kn = kb_names();
    let keymap = xkb::Keymap::new_from_names(&ctx, &kn.rules, &kn.model, &kn.layout, &kn.variant, if kn.options.is_empty() { None } else { Some(kn.options.clone()) }, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .or_else(|| xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS))
        .context("não consegui montar o mapa de teclas")?;
    let xstate = xkb::State::new(&keymap);

    let (tx, rx) = channel::<Ev>();
    let raw = Arc::new(Mutex::new([0.0f32; 10]));
    let live = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let child_pid = Arc::new(Mutex::new(None));
    spawn_spectrum(raw.clone(), live.clone(), stop.clone(), child_pid.clone());
    let (t2, stop2) = (tx.clone(), stop.clone());
    std::thread::spawn(move || {
        while !stop2.load(Ordering::Relaxed) {
            if t2.send(read_audio()).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(350));
        }
    });
    let (vol_tx, vol_rx) = channel::<u32>();
    std::thread::spawn(move || {
        while let Ok(mut v) = vol_rx.recv() {
            while let Ok(newer) = vol_rx.try_recv() {
                v = newer; // pulou a fila: só o último valor vale
            }
            if let Ok(b) = crate::audio::detect() {
                let _ = crate::audio::set_volume(b, v);
            }
        }
    });
    let st = eq::load();
    let mut app = App {
        conn,
        win,
        gc,
        frame: ImageSurface::create(Format::Rgb24, W as i32, H as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        vol: 0,
        muted: false,
        device: String::new(),
        eq_on: false,
        gains: st.gains,
        preset: st.preset.clone(),
        applied: st.gains,
        applied_preset: st.preset,
        applying: false,
        bars: [0.0; 10],
        raw,
        live,
        msg: None,
        drag: None,
        tx,
        rx,
        vol_tx,
        xstate,
        hover: None,
        t0: Instant::now(),
        quit: false,
        dirty: true,
        anim: false,
    };
    let mut moved = Instant::now();
    let mut frame_t = Instant::now();
    while !app.quit {
        while let Some(ev) = app.conn.poll_for_event()? {
            match ev {
                Event::KeyPress(e) => app.key(e.detail as u32),
                Event::KeyRelease(e) => {
                    app.xstate.update_key(xkb::Keycode::new(e.detail as u32), xkb::KeyDirection::Up);
                }
                Event::ButtonPress(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if x < 0.0 || y < 0.0 || x > W || y > H {
                        app.quit = true;
                        continue;
                    }
                    match e.detail {
                        1 => match app.hit(x, y) {
                            Some(Hit::Dial) => {
                                app.drag = Some(Hit::Dial);
                                app.dial_to(x, y);
                            }
                            Some(Hit::Minus) => app.set_volume(app.vol as i32 - 5),
                            Some(Hit::Plus) => app.set_volume(app.vol as i32 + 5),
                            Some(Hit::Mute) => app.toggle_mute(),
                            Some(Hit::EqSwitch) => app.toggle_eq(),
                            Some(Hit::Preset(i)) => app.set_preset(i),
                            Some(Hit::Fader(i)) => {
                                app.drag = Some(Hit::Fader(i));
                                app.set_gain(i, y);
                            }
                            Some(Hit::Apply) => app.apply_eq(),
                            Some(Hit::Undo) => app.undo_eq(),
                            None => {}
                        },
                        4 | 5 => {
                            let d = if e.detail == 4 { 5 } else { -5 };
                            match app.hit(x, y) {
                                Some(Hit::Fader(i)) => {
                                    let g = (app.gains[i] + d as f32 / 5.0 * 0.5).clamp(-12.0, 12.0);
                                    app.gains[i] = g;
                                    app.preset.clear();
                                    app.dirty = true;
                                }
                                _ if x < EQ_X - 10.0 => app.set_volume(app.vol as i32 + d),
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
                Event::ButtonRelease(e) => {
                    if let Some(Hit::Fader(i)) = app.drag.take() {
                        app.set_gain(i, e.event_y as f64);
                    }
                }
                Event::MotionNotify(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    match app.drag {
                        Some(Hit::Dial) => app.dial_to(x, y),
                        Some(Hit::Fader(i)) => app.set_gain(i, y),
                        _ => {
                            if moved.elapsed() > Duration::from_millis(16) {
                                moved = Instant::now();
                                let hv = app.hit(x, y);
                                if hv != app.hover {
                                    app.hover = hv;
                                    app.dirty = true;
                                }
                            }
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        while let Ok(ev) = app.rx.try_recv() {
            match ev {
                Ev::Audio { vol, muted, device, eq_on } => {
                    if app.drag != Some(Hit::Dial) {
                        app.vol = vol;
                        app.muted = muted;
                    }
                    app.device = device;
                    app.eq_on = eq_on;
                    app.dirty = true;
                }
                Ev::Msg(m) => app.say(m),
                Ev::Applied(g, p) => {
                    app.applying = false;
                    app.applied = g;
                    app.applied_preset = p;
                    app.say(if app.eq_on { "Aplicado ao som" } else { "Salvo · ligue o EQ para ouvir" });
                }
            }
        }
        // anima as barras do espectro (~30 quadros/s)
        if frame_t.elapsed() > Duration::from_millis(33) {
            frame_t = Instant::now();
            let raw = app.raw.lock().map(|g| *g).unwrap_or([0.0; 10]);
            let live = app.live.load(Ordering::Relaxed);
            let tt = app.t0.elapsed().as_secs_f32();
            for i in 0..10 {
                // sem captura (ou tudo em silêncio), uma respiração suave mostra que o painel está vivo
                let idle = if live { 0.0 } else { 0.06 + 0.04 * ((tt * 1.3 + i as f32 * 0.7).sin() * 0.5 + 0.5) };
                let target = if live { raw[i] } else { idle };
                app.bars[i] += (target - app.bars[i]) * 0.35;
            }
            app.anim = true;
        }
        if app.dirty {
            app.draw();
            app.present(0, H as usize)?;
        } else if app.anim {
            app.draw();
            // só o espectro mexeu: reenvia a faixa do quadro do EQ
            app.present(BOX_Y as usize, (BOX_Y + BOX_H) as usize + 1)?;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    stop.store(true, Ordering::Relaxed);
    if let Some(pid) = child_pid.lock().ok().and_then(|g| *g) {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
    let _ = app.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
    let _ = app.conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let _ = app.conn.destroy_window(app.win);
    let _ = app.conn.flush();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_acha_a_frequencia_de_um_seno() {
        let n = 1024;
        let k0 = 40; // bin do seno
        let mut re: Vec<f32> = (0..n).map(|i| (std::f32::consts::TAU * k0 as f32 * i as f32 / n as f32).sin()).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let mags: Vec<f32> = (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
        let (pico, _) = mags.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).unwrap();
        assert_eq!(pico, k0);
        assert!((mags[k0] - n as f32 / 2.0).abs() < 1.0, "amplitude de um seno unitário = N/2");
    }

    #[test]
    fn bandas_cobrem_o_espectro_sem_buracos_nem_inversao() {
        let b = band_bins(4096, 48000.0);
        assert_eq!(b.len(), 10);
        for (a, z) in &b {
            assert!(a < z && *z <= 2048);
        }
        assert!(b.windows(2).all(|w| w[0].0 <= w[1].0 && w[0].1 <= w[1].1 + 1));
        assert!(b[9].1 > b[8].1);
    }

    #[test]
    fn nivel_em_db() {
        assert_eq!(level(1.0), 1.0);
        assert!(level(0.001) > 0.1 && level(0.001) < 0.6);
        assert_eq!(level(0.0), 0.0);
    }

    #[test]
    fn geometria_dos_faders() {
        assert!((y_gain(gain_y(0.0)) - 0.0).abs() < 0.01);
        assert!((y_gain(gain_y(12.0)) - 12.0).abs() < 0.01);
        assert!((y_gain(gain_y(-12.0)) + 12.0).abs() < 0.01);
        assert_eq!(y_gain(FAD_TOP - 500.0), 12.0);
        assert!(fader_x(9) < W - 22.0 && fader_x(0) > EQ_X);
    }
}
