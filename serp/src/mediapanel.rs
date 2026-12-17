// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Painel do player (clique no título da faixa na barra): capa grande, título/artista/álbum, barra de progresso com busca,
//! aleatório, anterior, play/pausa, próxima, repetir, volume do player e, havendo vários players, um chip para cada.
//!
//! Mouse: clique/arraste na barra de progresso para ir a um ponto da faixa; arraste o volume ou role sobre ele.
//! Embaixo do player fica o equalizador de 10 bandas (liga/desliga, predefinições, faders e espectro ao vivo; ver eq.rs).
//! Teclado: E liga/desliga o EQ · Espaço play/pausa · ←/→ voltam/avançam 5 s · ↑/↓ volume · N/P próxima/anterior · Esc fecha.
//! Usa `playerctl` (qualquer player MPRIS: navegador, Spotify, mpv...).
use crate::eq;
use crate::lockui::{Anchor, Rgb, kb_names, layout, rrect, text_at};
use crate::{config::Settings, palette};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

const PAD: f64 = 18.0;
const ICONS: &str = "Symbols Nerd Font Mono";

/// Medidas do painel, calculadas a partir da largura e da altura escolhidas em *Painel de mídia* (serp).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lay {
    pub w: f64,
    pub h: f64,
    pub cover: f64,
    pub prog_y: f64,
    pub ctrl_y: f64,
    pub vol_y: f64,
    pub eq_head_y: f64,
    pub eq_pre_y: f64,
    pub eq_box_y: f64,
    pub eq_box_h: f64,
    pub fad_top: f64,
    pub fad_bot: f64,
    pub chip_y: f64,
}

pub const MIN_W: u32 = 420;
pub const MAX_W: u32 = 1000;
pub const MIN_H: u32 = 540;
pub const MAX_H: u32 = 900;

impl Lay {
    pub fn new(width: u32, height: u32) -> Lay {
        let (w, h) = (width.clamp(MIN_W, MAX_W) as f64, height.clamp(MIN_H, MAX_H) as f64);
        // o que sobra depois das linhas fixas (progresso, controles, volume, cabeçalho e predefinições do EQ, rodapé)
        // é dividido entre a capa e os faders do equalizador
        let free = h - 350.0;
        let cover = (free * 0.44).clamp(70.0, 230.0);
        let eq_box_h = (free - cover).max(110.0);
        let prog_y = 16.0 + cover + 104.0;
        let ctrl_y = prog_y + 42.0;
        let vol_y = ctrl_y + 52.0;
        let eq_head_y = vol_y + 30.0;
        let eq_pre_y = eq_head_y + 28.0;
        let eq_box_y = eq_pre_y + 34.0;
        Lay { w, h, cover, prog_y, ctrl_y, vol_y, eq_head_y, eq_pre_y, eq_box_y, eq_box_h, fad_top: eq_box_y + 18.0, fad_bot: eq_box_y + eq_box_h - 34.0, chip_y: eq_box_y + eq_box_h + 8.0 }
    }
}

static LAY: std::sync::OnceLock<Lay> = std::sync::OnceLock::new();

fn lay() -> &'static Lay {
    LAY.get_or_init(|| Lay::new(540, 612))
}

fn w() -> f64 {
    lay().w
}
fn h() -> f64 {
    lay().h
}
fn prog_x0() -> f64 {
    PAD + 44.0
}
fn prog_x1() -> f64 {
    lay().w - PAD - 44.0
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    pub player: String,
    pub status: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub cover: Option<std::path::PathBuf>,
    pub len: f64,
    pub pos: f64,
    pub vol: f64,
    pub loop_: String,
    pub shuffle: bool,
}

enum Ev {
    Info(Option<Info>, Vec<String>),
    /// resultado de ligar/desligar o EQ: (erro, está ligado agora)
    Eq(Option<String>, bool),
    /// o Aplicar terminou: ganhos e predefinição que foram para o PipeWire
    Applied([f32; 10], String),
}

fn out(args: &[&str]) -> String {
    Command::new("playerctl").args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

/// "125.4" ou microssegundos -> segundos
pub fn mmss(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Linha do `playerctl metadata --format` (campos separados por \x1f) -> Info. Posição e duração chegam em microssegundos.
pub fn parse_info(line: &str) -> Option<Info> {
    let f: Vec<&str> = line.trim_end_matches('\n').split('\u{1f}').collect();
    if f.len() < 11 {
        return None;
    }
    let (status, title) = (f[0], f[2]);
    if status != "Playing" && status != "Paused" {
        return None;
    }
    let num = |s: &str| s.trim().parse::<f64>().unwrap_or(0.0);
    Some(Info {
        status: status.into(),
        artist: f[1].into(),
        title: title.into(),
        album: f[3].into(),
        cover: crate::controlcenter::cover_path(f[4]),
        len: num(f[5]) / 1e6,
        pos: num(f[6]) / 1e6,
        vol: num(f[7]).clamp(0.0, 1.0),
        loop_: f[8].into(),
        shuffle: f[9].eq_ignore_ascii_case("on") || f[9].eq_ignore_ascii_case("true"),
        player: f[10].into(),
    })
}

fn read(player: Option<&str>) -> (Option<Info>, Vec<String>) {
    // dados de exemplo (NORI_DEMO=1) para capturas de tela e documentação
    if std::env::var_os("NORI_DEMO").is_some() {
        let info = Info { player: "spotify".into(), status: "Playing".into(), artist: "Nirvana".into(), title: "Something in the Way".into(), album: "Nevermind".into(), cover: std::env::var("NORI_DEMO_COVER").ok().map(std::path::PathBuf::from), len: 228.0, pos: 83.0, vol: 0.8, loop_: "None".into(), shuffle: true };
        return (Some(info), vec!["spotify".into(), "firefox".into()]);
    }
    let players: Vec<String> = out(&["-l"]).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let fmt = "{{status}}\u{1f}{{artist}}\u{1f}{{title}}\u{1f}{{album}}\u{1f}{{mpris:artUrl}}\u{1f}{{mpris:length}}\u{1f}{{position}}\u{1f}{{volume}}\u{1f}{{loop}}\u{1f}{{shuffle}}\u{1f}{{playerName}}";
    let pick = player.filter(|p| players.iter().any(|q| q == p)).map(String::from).or_else(|| {
        // sem escolha: o que está tocando; senão o primeiro
        players.iter().find(|p| out(&["-p", p, "status"]).trim() == "Playing").cloned().or_else(|| players.first().cloned())
    });
    let info = pick.as_deref().and_then(|p| parse_info(&out(&["-p", p, "metadata", "--format", fmt])).map(|mut i| {
        i.player = p.to_string();
        i
    }));
    (info, players)
}

#[derive(Clone, Copy)]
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

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Shuffle,
    Prev,
    Play,
    Next,
    Loop,
    Seek,
    Vol,
    Chip(usize),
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
    info: Option<Info>,
    players: Vec<String>,
    chosen: Arc<Mutex<Option<String>>>,
    /// instante em que `info.pos` foi lido: a barra anda sozinha entre as leituras
    read_at: Instant,
    cover: Option<(std::path::PathBuf, Option<ImageSurface>)>,
    drag: Option<Hit>,
    seek_to: Option<f64>,
    rx: Receiver<Ev>,
    tx: Sender<Ev>,
    xstate: xkb::State,
    hover: Option<Hit>,
    quit: bool,
    dirty: bool,
    // equalizador
    eq_on: bool,
    /// rascunho na tela; só vai para o som no Aplicar (o painel nunca espera o PipeWire)
    gains: [f32; 10],
    preset: String,
    applied: [f32; 10],
    applied_preset: String,
    applying: bool,
    /// só o espectro mudou: reenvia apenas o quadro do EQ
    anim: bool,
    bars: [f32; 10],
    raw: Arc<Mutex<[f32; 10]>>,
    live: Arc<AtomicBool>,
    t0: Instant,
    msg: Option<(String, Instant)>,
}

fn fader_x(i: usize) -> f64 {
    let x0 = PAD + 30.0;
    let cw = (w() - PAD - x0) / 10.0;
    x0 + cw * (i as f64 + 0.5)
}

fn gain_y(g: f32) -> f64 {
    lay().fad_bot - (g as f64 + 12.0) / 24.0 * (lay().fad_bot - lay().fad_top)
}

fn y_gain(y: f64) -> f32 {
    ((lay().fad_bot - y) / (lay().fad_bot - lay().fad_top) * 24.0 - 12.0).clamp(-12.0, 12.0) as f32
}

/// Botões Desfazer / Aplicar: na linha do título do EQ, à esquerda do interruptor.
fn apply_rect() -> (f64, f64, f64, f64) {
    (w() - PAD - 108.0 - 8.0 - 72.0, lay().eq_head_y - 2.0, 72.0, 28.0)
}
fn undo_rect() -> (f64, f64, f64, f64) {
    (w() - PAD - 108.0 - 8.0 - 72.0 - 6.0 - 68.0, lay().eq_head_y - 2.0, 68.0, 28.0)
}
fn inside(r: (f64, f64, f64, f64), x: f64, y: f64) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

fn preset_rect(i: usize) -> (f64, f64, f64, f64) {
    let n = eq::PRESETS.len() as f64;
    let cw = (w() - 2.0 * PAD - 5.0 * (n - 1.0)) / n;
    (PAD + i as f64 * (cw + 5.0), lay().eq_pre_y, cw, 26.0)
}

fn ctrl_x(i: usize) -> f64 {
    w() / 2.0 + (i as f64 - 2.0) * 58.0
}

impl App {
    fn cur_pos(&self) -> f64 {
        match (&self.info, self.seek_to) {
            (_, Some(p)) => p,
            (Some(i), None) => {
                let adv = if i.status == "Playing" { self.read_at.elapsed().as_secs_f64() } else { 0.0 };
                (i.pos + adv).min(if i.len > 0.0 { i.len } else { f64::MAX })
            }
            _ => 0.0,
        }
    }

    fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        if (lay().prog_y - 14.0..=lay().prog_y + 14.0).contains(&y) && (prog_x0() - 8.0..=prog_x1() + 8.0).contains(&x) {
            return Some(Hit::Seek);
        }
        if (lay().ctrl_y - 24.0..=lay().ctrl_y + 24.0).contains(&y) {
            for (i, h) in [Hit::Shuffle, Hit::Prev, Hit::Play, Hit::Next, Hit::Loop].into_iter().enumerate() {
                if (x - ctrl_x(i)).abs() < 28.0 {
                    return Some(h);
                }
            }
        }
        if (lay().vol_y - 16.0..=lay().vol_y + 16.0).contains(&y) && (prog_x0() - 8.0..=prog_x1() + 8.0).contains(&x) {
            return Some(Hit::Vol);
        }
        if inside(apply_rect(), x, y) {
            return Some(Hit::Apply);
        }
        if inside(undo_rect(), x, y) {
            return Some(Hit::Undo);
        }
        if (lay().eq_head_y - 2.0..=lay().eq_head_y + 28.0).contains(&y) && x >= w() - PAD - 112.0 {
            return Some(Hit::EqSwitch);
        }
        for i in 0..eq::PRESETS.len() {
            let (rx, ry, rw, rh) = preset_rect(i);
            if x >= rx && x <= rx + rw && y >= ry && y <= ry + rh {
                return Some(Hit::Preset(i));
            }
        }
        if (lay().fad_top - 12.0..=lay().fad_bot + 12.0).contains(&y) {
            for i in 0..10 {
                if (x - fader_x(i)).abs() < 15.0 {
                    return Some(Hit::Fader(i));
                }
            }
        }
        if self.players.len() > 1 && (lay().chip_y..=lay().chip_y + 28.0).contains(&y) {
            let n = self.players.len().min(4);
            let cw = (w() - 2.0 * PAD) / n as f64;
            let i = ((x - PAD) / cw) as usize;
            if x >= PAD && i < n {
                return Some(Hit::Chip(i));
            }
        }
        None
    }

    fn pc(&self, args: &[&str]) {
        let mut a: Vec<String> = vec![];
        if let Some(i) = &self.info {
            a.push("-p".into());
            a.push(i.player.clone());
        }
        a.extend(args.iter().map(|s| s.to_string()));
        let tx = self.tx.clone();
        let chosen = self.chosen.lock().ok().and_then(|g| g.clone());
        std::thread::spawn(move || {
            let _ = Command::new("playerctl").args(&a).stdout(Stdio::null()).stderr(Stdio::null()).status();
            std::thread::sleep(Duration::from_millis(180));
            let (i, p) = read(chosen.as_deref());
            let _ = tx.send(Ev::Info(i, p));
        });
    }

    fn set_vol(&mut self, v: f64) {
        let v = v.clamp(0.0, 1.0);
        if let Some(i) = &mut self.info {
            i.vol = v;
        }
        self.pc(&["volume", &format!("{v:.2}")]);
        self.dirty = true;
    }

    fn seek_x(&mut self, x: f64, commit: bool) {
        let Some(i) = &self.info else { return };
        if i.len <= 0.0 {
            return;
        }
        let f = ((x - prog_x0()) / (prog_x1() - prog_x0())).clamp(0.0, 1.0);
        let t = f * i.len;
        if commit {
            self.pc(&["position", &format!("{t:.1}")]);
            if let Some(i) = &mut self.info {
                i.pos = t;
            }
            self.read_at = Instant::now();
            self.seek_to = None;
        } else {
            self.seek_to = Some(t);
        }
        self.dirty = true;
    }

    fn click(&mut self, h: Hit, x: f64) {
        match h {
            Hit::Play => self.pc(&["play-pause"]),
            Hit::Prev => self.pc(&["previous"]),
            Hit::Next => self.pc(&["next"]),
            Hit::Shuffle => self.pc(&["shuffle", "toggle"]),
            Hit::Loop => {
                let next = match self.info.as_ref().map(|i| i.loop_.as_str()) {
                    Some("None") => "Playlist",
                    Some("Playlist") => "Track",
                    _ => "None",
                };
                self.pc(&["loop", next]);
            }
            Hit::Seek => {
                self.drag = Some(Hit::Seek);
                self.seek_x(x, false);
            }
            Hit::Vol => {
                self.drag = Some(Hit::Vol);
                self.set_vol((x - prog_x0()) / (prog_x1() - prog_x0()));
            }
            Hit::EqSwitch => {
                self.eq_on = !self.eq_on;
                self.msg = Some((if self.eq_on { "Ligando o equalizador…".into() } else { "Desligando o equalizador…".into() }, Instant::now()));
                let (tx, want) = (self.tx.clone(), self.eq_on);
                std::thread::spawn(move || {
                    let r = if want { eq::start() } else { eq::stop() };
                    let _ = tx.send(Ev::Eq(if r.is_ok() { None } else { Some(format!("EQ: {:#}", r.unwrap_err()).chars().take(60).collect()) }, eq::chain_pid().is_some() && eq::default_sink() == eq::SINK));
                });
            }
            Hit::Preset(i) => {
                let (id, _, g) = eq::PRESETS[i];
                self.gains = g;
                self.preset = id.into();
            }
            Hit::Apply => self.apply_eq(),
            Hit::Undo => self.undo_eq(),
            Hit::Fader(i) => {
                self.drag = Some(Hit::Fader(i));
                // o clique é tratado em set_gain (precisa do y): ver ButtonPress
            }
            Hit::Chip(i) => {
                if let Some(p) = self.players.get(i).cloned() {
                    if let Ok(mut g) = self.chosen.lock() {
                        *g = Some(p.clone());
                    }
                    let tx = self.tx.clone();
                    std::thread::spawn(move || {
                        let (i, pl) = read(Some(&p));
                        let _ = tx.send(Ev::Info(i, pl));
                    });
                }
            }
        }
        self.dirty = true;
    }

    fn key(&mut self, kc: u32) {
        use xkbcommon::xkb::keysyms as k;
        let code = xkb::Keycode::new(kc);
        let sym = self.xstate.key_get_one_sym(code).raw();
        let utf8 = self.xstate.key_get_utf8(code);
        self.xstate.update_key(code, xkb::KeyDirection::Down);
        match sym {
            k::KEY_Escape => self.quit = true,
            k::KEY_space => self.pc(&["play-pause"]),
            k::KEY_Return | k::KEY_KP_Enter => self.apply_eq(),
            k::KEY_Left => self.pc(&["position", "5-"]),
            k::KEY_Right => self.pc(&["position", "5+"]),
            k::KEY_Up => {
                let v = self.info.as_ref().map(|i| i.vol).unwrap_or(0.5) + 0.05;
                self.set_vol(v)
            }
            k::KEY_Down => {
                let v = self.info.as_ref().map(|i| i.vol).unwrap_or(0.5) - 0.05;
                self.set_vol(v)
            }
            _ => match utf8.as_str() {
                "e" | "E" => self.click(Hit::EqSwitch, 0.0),
                "z" | "Z" => self.undo_eq(),
                "n" | "N" => self.pc(&["next"]),
                "p" | "P" => self.pc(&["previous"]),
                _ => {}
            },
        }
        self.dirty = true;
    }

    fn load_cover(&mut self) {
        let want = self.info.as_ref().and_then(|m| m.cover.clone());
        match (&self.cover, want) {
            (Some((p, _)), Some(w)) if *p == w => {}
            (_, Some(w)) => {
                let surf = image::open(&w).ok().and_then(|i| crate::clippick::bgra(&i.thumbnail(420, 420).to_rgba8()));
                self.cover = Some((w, surf));
            }
            (_, None) => self.cover = None,
        }
    }

    fn draw(&mut self) {
        self.load_cover();
        let pos = self.cur_pos();
        let cr = Context::new(&self.frame).unwrap();
        let pal = self.pal;
        let p = &pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        col(p.bg);
        let _ = cr.paint();
        let (cx, cy) = ((w() - lay().cover) / 2.0, PAD);
        rrect(&cr, cx, cy, lay().cover, lay().cover, 22.0);
        match &self.cover {
            Some((_, Some(img))) => {
                cr.save().ok();
                cr.clip();
                cr.translate(cx, cy);
                let k = lay().cover / img.width().max(1) as f64;
                cr.scale(k, k);
                let _ = cr.set_source_surface(img, 0.0, 0.0);
                let _ = cr.paint();
                cr.restore().ok();
            }
            _ => {
                col(p.surface);
                let _ = cr.fill();
                text_at(&cr, "󰎇", ICONS, w() / 2.0, cy + lay().cover / 2.0 - 36.0, 72.0, p.subtext, 0.8, false, Anchor::Center, false);
            }
        }
        let Some(i) = self.info.clone() else {
            text_at(&cr, "Nada tocando", &font, w() / 2.0, cy + lay().cover + 24.0, 18.0, p.text, 1.0, true, Anchor::Center, false);
            text_at(&cr, "Abra um player para controlar aqui", &font, w() / 2.0, cy + lay().cover + 52.0, 12.0, p.subtext, 1.0, false, Anchor::Center, false);
            self.draw_eq(&cr);
            return;
        };
        let clip_c = |cr: &Context, t: &str, y: f64, px: f64, c: Rgb, bold: bool| {
            // corta com reticências para caber na largura
            let max = w() - 2.0 * PAD;
            let width = |x: &str| layout(cr, x, &font, px, bold).pixel_size().0 as f64;
            let mut txt: String = t.to_string();
            if width(&txt) > max {
                let chars: Vec<char> = t.chars().collect();
                let mut n = chars.len();
                while n > 1 {
                    n -= 1;
                    let cand: String = chars[..n].iter().collect::<String>().trim_end().to_string() + "…";
                    if width(&cand) <= max {
                        txt = cand;
                        break;
                    }
                }
            }
            text_at(cr, &txt, &font, w() / 2.0, y, px, c, 1.0, bold, Anchor::Center, false);
        };
        clip_c(&cr, &i.title, cy + lay().cover + 16.0, 17.0, p.text, true);
        clip_c(&cr, if i.artist.is_empty() { "—" } else { &i.artist }, cy + lay().cover + 42.0, 13.0, p.subtext, false);
        if !i.album.is_empty() {
            clip_c(&cr, &i.album, cy + lay().cover + 62.0, 11.0, p.subtext, false);
        }
        // progresso
        let f = if i.len > 0.0 { (pos / i.len).clamp(0.0, 1.0) } else { 0.0 };
        text_at(&cr, &mmss(pos), &font, PAD, lay().prog_y - 8.0, 11.0, p.subtext, 1.0, false, Anchor::Left, false);
        text_at(&cr, &if i.len > 0.0 { mmss(i.len) } else { "ao vivo".into() }, &font, w() - PAD, lay().prog_y - 8.0, 11.0, p.subtext, 1.0, false, Anchor::Right, false);
        rrect(&cr, prog_x0(), lay().prog_y - 3.0, prog_x1() - prog_x0(), 6.0, 3.0);
        col(p.surface_hi);
        let _ = cr.fill();
        let fx = prog_x0() + (prog_x1() - prog_x0()) * f;
        if fx > prog_x0() + 1.0 {
            rrect(&cr, prog_x0(), lay().prog_y - 3.0, fx - prog_x0(), 6.0, 3.0);
            col(p.primary);
            let _ = cr.fill();
        }
        if i.len > 0.0 {
            cr.arc(fx, lay().prog_y, if self.drag == Some(Hit::Seek) || self.hover == Some(Hit::Seek) { 8.0 } else { 6.0 }, 0.0, std::f64::consts::TAU);
            col(p.primary);
            let _ = cr.fill();
        }
        // controles
        let loop_icon = match i.loop_.as_str() {
            "Track" => "󰑘",
            _ => "󰑖",
        };
        let btns: [(&str, Hit, bool); 5] = [
            ("󰒟", Hit::Shuffle, i.shuffle),
            ("󰒮", Hit::Prev, false),
            (if i.status == "Playing" { "󰏤" } else { "󰐊" }, Hit::Play, true),
            ("󰒭", Hit::Next, false),
            (loop_icon, Hit::Loop, i.loop_ == "Track" || i.loop_ == "Playlist"),
        ];
        for (n, (ic, h, on)) in btns.iter().enumerate() {
            let x = ctrl_x(n);
            let hot = self.hover == Some(*h);
            if *h == Hit::Play {
                cr.arc(x, lay().ctrl_y, 26.0, 0.0, std::f64::consts::TAU);
                col(if hot { p.text } else { p.primary });
                let _ = cr.fill();
                text_at(&cr, ic, ICONS, x, lay().ctrl_y - 15.0, 30.0, p.on_primary, 1.0, false, Anchor::Center, false);
            } else {
                if hot {
                    cr.arc(x, lay().ctrl_y, 22.0, 0.0, std::f64::consts::TAU);
                    col(p.surface_hi);
                    let _ = cr.fill();
                }
                text_at(&cr, ic, ICONS, x, lay().ctrl_y - 12.0, 24.0, if *on { p.primary } else { p.text }, if *on || hot { 1.0 } else { 0.85 }, false, Anchor::Center, false);
            }
        }
        // volume do player
        text_at(&cr, if i.vol <= 0.01 { "󰝟" } else { "󰕾" }, ICONS, PAD + 6.0, lay().vol_y - 11.0, 20.0, p.subtext, 1.0, false, Anchor::Left, false);
        rrect(&cr, prog_x0(), lay().vol_y - 3.0, prog_x1() - prog_x0(), 6.0, 3.0);
        col(p.surface_hi);
        let _ = cr.fill();
        let vx = prog_x0() + (prog_x1() - prog_x0()) * i.vol;
        if vx > prog_x0() + 1.0 {
            rrect(&cr, prog_x0(), lay().vol_y - 3.0, vx - prog_x0(), 6.0, 3.0);
            col(p.primary);
            let _ = cr.fill();
        }
        cr.arc(vx, lay().vol_y, if self.drag == Some(Hit::Vol) || self.hover == Some(Hit::Vol) { 8.0 } else { 6.0 }, 0.0, std::f64::consts::TAU);
        col(p.primary);
        let _ = cr.fill();
        text_at(&cr, &format!("{}%", (i.vol * 100.0).round() as i32), &font, w() - PAD, lay().vol_y - 9.0, 12.0, p.text, 1.0, false, Anchor::Right, false);
        // players
        if self.players.len() > 1 {
            let n = self.players.len().min(4);
            let cw = (w() - 2.0 * PAD) / n as f64;
            for (k, name) in self.players.iter().take(n).enumerate() {
                let sel = name == &i.player;
                rrect(&cr, PAD + k as f64 * cw + 2.0, lay().chip_y, cw - 4.0, 28.0, 14.0);
                col(if sel { p.primary } else if self.hover == Some(Hit::Chip(k)) { p.surface_hi } else { p.surface });
                let _ = cr.fill();
                let short = name.split('.').next().unwrap_or(name);
                text_at(&cr, short, &font, PAD + k as f64 * cw + cw / 2.0, lay().chip_y + 6.0, 12.0, if sel { p.on_primary } else { p.subtext }, 1.0, sel, Anchor::Center, false);
            }
        }
        self.draw_eq(&cr);
    }

    fn pending(&self) -> bool {
        self.gains != self.applied || self.preset != self.applied_preset
    }

    /// Arrastar só muda o rascunho (instantâneo); o som muda no Aplicar.
    fn set_gain(&mut self, band: usize, y: f64) {
        let g = (y_gain(y) * 2.0).round() / 2.0;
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

    fn draw_eq(&mut self, cr: &Context) {
        let p = &self.pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        let mixc = |a: Rgb, b: Rgb, t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        let ramp = |t: f64| if t < 0.5 { mixc(p.primary, p.secondary, t * 2.0) } else { mixc(p.secondary, p.tertiary, (t - 0.5) * 2.0) };
        text_at(cr, "Equalizador", &font, PAD, lay().eq_head_y + 2.0, 15.0, p.text, 1.0, true, Anchor::Left, false);
        rrect(cr, w() - PAD - 108.0, lay().eq_head_y - 2.0, 108.0, 28.0, 14.0);
        col(if self.eq_on { p.primary } else { p.surface_hi });
        let _ = cr.fill();
        text_at(cr, if self.eq_on { "EQ ligado" } else { "EQ desligado" }, &font, w() - PAD - 54.0, lay().eq_head_y + 3.0, 12.0, if self.eq_on { p.on_primary } else { p.subtext }, 1.0, true, Anchor::Center, false);
        for (i, (id, name, _)) in eq::PRESETS.iter().enumerate() {
            let (rx, ry, rw, rh) = preset_rect(i);
            let sel = self.preset == *id;
            rrect(cr, rx, ry, rw, rh, 13.0);
            col(if sel { p.primary } else if self.hover == Some(Hit::Preset(i)) { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            text_at(cr, name, &font, rx + rw / 2.0, ry + 5.0, 11.0, if sel { p.on_primary } else { p.subtext }, 1.0, sel, Anchor::Center, false);
        }
        rrect(cr, PAD, lay().eq_box_y, w() - 2.0 * PAD, lay().eq_box_h, 14.0);
        col(p.surface);
        let _ = cr.fill();
        let zero = gain_y(0.0);
        for (db, label) in [(12.0f32, "+12"), (0.0, "0"), (-12.0, "−12")] {
            let y = gain_y(db);
            cr.new_path();
            cr.set_line_width(1.0);
            col(mixc(p.surface, p.subtext, if db == 0.0 { 0.45 } else { 0.18 }));
            cr.move_to(PAD + 32.0, y);
            cr.line_to(w() - PAD - 6.0, y);
            let _ = cr.stroke();
            text_at(cr, label, &font, PAD + 26.0, y - 6.0, 9.0, p.subtext, 0.8, false, Anchor::Right, false);
        }
        let live = self.live.load(Ordering::Relaxed);
        let cw = (w() - PAD - (PAD + 30.0)) / 10.0;
        for i in 0..10 {
            let x = fader_x(i);
            let c = ramp(i as f64 / 9.0);
            let sh = self.bars[i] as f64 * (lay().fad_bot - lay().fad_top);
            if sh > 3.0 {
                rrect(cr, x - cw * 0.3, lay().fad_bot - sh, cw * 0.6, sh, 3.0);
                cr.set_source_rgba(c[0], c[1], c[2], if live { 0.34 } else { 0.12 });
                let _ = cr.fill();
            }
            cr.new_path();
            cr.set_line_width(3.0);
            col(p.surface_hi);
            cr.move_to(x, lay().fad_top);
            cr.line_to(x, lay().fad_bot);
            let _ = cr.stroke();
            let ky = gain_y(self.gains[i]);
            let active = if self.eq_on { c } else { mixc(c, p.subtext, 0.7) };
            cr.set_line_width(3.5);
            col(active);
            cr.move_to(x, zero);
            cr.line_to(x, ky);
            let _ = cr.stroke();
            let hot = self.hover == Some(Hit::Fader(i)) || self.drag == Some(Hit::Fader(i));
            cr.new_path();
            cr.arc(x, ky, if hot { 7.0 } else { 5.5 }, 0.0, std::f64::consts::TAU);
            col(p.text);
            let _ = cr.fill_preserve();
            col(active);
            cr.set_line_width(1.8);
            let _ = cr.stroke();
            text_at(cr, eq::LABELS[i], &font, x, lay().fad_bot + 16.0, 9.5, p.subtext, 1.0, false, Anchor::Center, false);
            if hot {
                text_at(cr, &format!("{:+.1}", self.gains[i]), &font, x, (ky - 22.0).max(lay().eq_box_y + 2.0), 10.0, p.text, 1.0, true, Anchor::Center, false);
            }
        }
        // Desfazer / Aplicar: o som só muda no Aplicar
        let pend = self.pending();
        let on = pend && !self.applying;
        for (r, label, hit, main) in [(undo_rect(), "Desfazer", Hit::Undo, false), (apply_rect(), if self.applying { "Aplicando…" } else { "Aplicar" }, Hit::Apply, true)] {
            rrect(cr, r.0, r.1, r.2, r.3, 14.0);
            let hov = on && self.hover == Some(hit);
            col(match (main, on) {
                (true, true) => if hov { mixc(p.primary, p.text, 0.2) } else { p.primary },
                (false, true) => if hov { p.surface_hi } else { p.surface },
                _ => mixc(p.bg, p.surface, 0.6),
            });
            let _ = cr.fill();
            let tc = match (main, on) {
                (true, true) => p.on_primary,
                (_, true) => p.text,
                _ => p.subtext,
            };
            text_at(cr, label, &font, r.0 + r.2 / 2.0, r.1 + 6.0, 11.5, tc, if on || self.applying { 1.0 } else { 0.55 }, main && on, Anchor::Center, false);
        }
        let fresh = self.msg.as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(5));
        let note = match fresh {
            Some((m, _)) => Some((m.clone(), p.subtext)),
            // com os botões de player visíveis não há linha livre: o Aplicar aceso já avisa
            None if pend && self.players.len() <= 1 => Some(("● alterações não aplicadas — Enter aplica, Z desfaz".to_string(), p.primary)),
            None => None,
        };
        if let Some((m, c)) = note {
            text_at(cr, &m, &font, w() / 2.0, lay().eq_box_y + lay().eq_box_h + 4.0, 10.5, c, 1.0, false, Anchor::Center, false);
        }
    }

    /// Envia ao X só as linhas `y0..y1` (animar o espectro não reenvia a capa nem os controles).
    fn present(&mut self, y0: usize, y1: usize) -> Result<()> {
        self.frame.flush();
        let stride = self.frame.stride() as usize;
        let data = self.frame.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
        let row = w() as usize * 4;
        let per = (self.conn.maximum_request_bytes().saturating_sub(64) / row).max(1);
        let depth = self.conn.setup().roots[0].root_depth;
        let end = y1.min(h() as usize);
        let mut y = y0;
        while y < end {
            let n = per.min(end - y);
            let mut buf = Vec::with_capacity(n * row);
            for k in 0..n {
                buf.extend_from_slice(&data[(y + k) * stride..(y + k) * stride + row]);
            }
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.win, self.gc, w() as u16, n as u16, 0, y as i16, 0, depth, &buf)?;
            y += n;
        }
        self.conn.flush()?;
        self.dirty = false;
        self.anim = false;
        Ok(())
    }
}

fn pid_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-mediapanel.pid")
}

/// Abre o painel; se já estiver aberto, fecha (o mesmo clique abre e fecha).
pub fn run() -> Result<()> {
    let s = Settings::load()?;
    let _ = LAY.set(Lay::new(s.media.width, s.media.height));
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if pid != std::process::id() as i32
            && std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false)
            && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("media")).unwrap_or(false)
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
            // o monitor onde está o mouse (onde você clicou)
            if let Some(m) = r.monitors.iter().find(|m| px0 >= m.x as i32 && px0 < m.x as i32 + m.width as i32 && py0 >= m.y as i32 && py0 < m.y as i32 + m.height as i32).or(r.monitors.first()) {
                (mx, my, mw, mh) = (m.x as i32, m.y as i32, m.width as i32, m.height as i32);
            }
        }
    }
    // abre colado à barra, centralizado no ponto do clique (ou ao lado dela, em barras laterais)
    let off = (s.bar.width + s.bar.margin) as i32 + 10;
    let clampx = |x: i32| x.clamp(mx + 8, mx + mw - w() as i32 - 8);
    let clampy = |y: i32| y.clamp(my + 8, my + mh - h() as i32 - 8);
    let (px, py) = match s.bar.position.as_str() {
        "left" => (mx + off, clampy(py0 - h() as i32 / 2)),
        "right" => (mx + mw - w() as i32 - off, clampy(py0 - h() as i32 / 2)),
        "bottom" => (clampx(px0 - w() as i32 / 2), my + mh - h() as i32 - off),
        _ => (clampx(px0 - w() as i32 / 2), my + off),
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
        w() as u16,
        h() as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
    )?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-media\0SerpMedia\0")?;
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
    let chosen: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let (t2, c2) = (tx.clone(), chosen.clone());
    std::thread::spawn(move || {
        loop {
            let sel = c2.lock().ok().and_then(|g| g.clone());
            let (i, p) = read(sel.as_deref());
            if t2.send(Ev::Info(i, p)).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(900));
        }
    });
    let raw = Arc::new(Mutex::new([0.0f32; 10]));
    let live = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let child_pid = Arc::new(Mutex::new(None));
    crate::audiopanel::spawn_spectrum(raw.clone(), live.clone(), stop.clone(), child_pid.clone());
    let eqst = eq::load();
    let mut app = App {
        conn,
        win,
        gc,
        frame: ImageSurface::create(Format::Rgb24, w() as i32, h() as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        info: None,
        players: vec![],
        chosen,
        read_at: Instant::now(),
        cover: None,
        drag: None,
        seek_to: None,
        rx,
        tx,
        xstate,
        hover: None,
        quit: false,
        dirty: true,
        eq_on: eq::chain_pid().is_some() && eq::default_sink() == eq::SINK,
        gains: eqst.gains,
        preset: eqst.preset.clone(),
        applied: eqst.gains,
        applied_preset: eqst.preset,
        applying: false,
        anim: false,
        bars: [0.0; 10],
        raw,
        live,
        t0: Instant::now(),
        msg: None,
    };
    let mut moved = Instant::now();
    let mut tick = Instant::now();
    let mut eq_t = Instant::now();
    while !app.quit {
        while let Some(ev) = app.conn.poll_for_event()? {
            match ev {
                Event::KeyPress(e) => app.key(e.detail as u32),
                Event::KeyRelease(e) => {
                    app.xstate.update_key(xkb::Keycode::new(e.detail as u32), xkb::KeyDirection::Up);
                }
                Event::ButtonPress(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if x < 0.0 || y < 0.0 || x > w() || y > h() {
                        app.quit = true;
                        continue;
                    }
                    match e.detail {
                        1 => {
                            if let Some(h) = app.hit(x, y) {
                                app.click(h, x);
                                if let Hit::Fader(i) = h {
                                    app.set_gain(i, y);
                                }
                            }
                        }
                        4 | 5 => {
                            if let Some(Hit::Fader(i)) = app.hit(x, y) {
                                app.gains[i] = (app.gains[i] + if e.detail == 4 { 0.5 } else { -0.5 }).clamp(-12.0, 12.0);
                                app.preset.clear();
                                app.dirty = true;
                            } else if app.hit(x, y) == Some(Hit::Vol) {
                                let d = if e.detail == 4 { 0.05 } else { -0.05 };
                                let v = app.info.as_ref().map(|i| i.vol).unwrap_or(0.5) + d;
                                app.set_vol(v);
                            } else if app.hit(x, y) == Some(Hit::Seek) {
                                app.pc(&["position", if e.detail == 4 { "5+" } else { "5-" }]);
                            }
                        }
                        _ => {}
                    }
                }
                Event::ButtonRelease(e) => {
                    if let Some(d) = app.drag.take() {
                        match d {
                            Hit::Seek => app.seek_x(e.event_x as f64, true),
                            Hit::Fader(i) => app.set_gain(i, e.event_y as f64),
                            _ => {}
                        }
                    }
                }
                Event::MotionNotify(e) => {
                    let x = e.event_x as f64;
                    match app.drag {
                        Some(Hit::Seek) => app.seek_x(x, false),
                        Some(Hit::Vol) => app.set_vol((x - prog_x0()) / (prog_x1() - prog_x0())),
                        Some(Hit::Fader(i)) => app.set_gain(i, e.event_y as f64),
                        _ => {
                            if moved.elapsed() > Duration::from_millis(16) {
                                moved = Instant::now();
                                let hv = app.hit(x, e.event_y as f64);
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
                Ev::Info(i, p) => {
                    if app.drag.is_none() {
                        app.info = i;
                        app.players = p;
                        app.read_at = Instant::now();
                        app.dirty = true;
                    }
                }
                Ev::Eq(err, on) => {
                    app.eq_on = on;
                    if let Some(e) = err {
                        app.msg = Some((e, Instant::now()));
                    }
                    app.dirty = true;
                }
                Ev::Applied(g, p) => {
                    app.applying = false;
                    app.applied = g;
                    app.applied_preset = p;
                    app.msg = Some((if app.eq_on { "Aplicado ao som".into() } else { "Salvo · ligue o EQ para ouvir".into() }, Instant::now()));
                    app.dirty = true;
                }
            }
        }
        // espectro do EQ (~30 quadros/s)
        if eq_t.elapsed() > Duration::from_millis(33) {
            eq_t = Instant::now();
            let raw = app.raw.lock().map(|g| *g).unwrap_or([0.0; 10]);
            let live = app.live.load(Ordering::Relaxed);
            let tt = app.t0.elapsed().as_secs_f32();
            for i in 0..10 {
                let target = if live { raw[i] } else { 0.05 + 0.03 * ((tt * 1.3 + i as f32 * 0.7).sin() * 0.5 + 0.5) };
                app.bars[i] += (target - app.bars[i]) * 0.35;
            }
            app.anim = true;
        }
        // a barra de progresso anda sozinha enquanto toca
        if app.info.as_ref().is_some_and(|i| i.status == "Playing") && tick.elapsed() > Duration::from_millis(250) {
            tick = Instant::now();
            app.dirty = true;
        }
        if app.dirty {
            app.draw();
            app.present(0, h() as usize)?;
        } else if app.anim {
            app.draw();
            app.present(lay().eq_box_y as usize, (lay().eq_box_y + lay().eq_box_h) as usize + 1)?;
        }
        std::thread::sleep(Duration::from_millis(10));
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
    fn tempos() {
        assert_eq!(mmss(0.0), "0:00");
        assert_eq!(mmss(125.4), "2:05");
        assert_eq!(mmss(3725.0), "1:02:05");
        assert_eq!(mmss(-3.0), "0:00");
    }

    #[test]
    fn le_a_linha_do_playerctl() {
        let l = "Playing\u{1f}Nirvana\u{1f}Something in the Way\u{1f}Nevermind\u{1f}\u{1f}228000000\u{1f}60500000\u{1f}0.8\u{1f}None\u{1f}Off\u{1f}spotify\n";
        let i = parse_info(l).unwrap();
        assert_eq!((i.title.as_str(), i.artist.as_str(), i.album.as_str()), ("Something in the Way", "Nirvana", "Nevermind"));
        assert_eq!((i.len, i.pos, i.vol), (228.0, 60.5, 0.8));
        assert!(!i.shuffle && i.status == "Playing" && i.player == "spotify" && i.cover.is_none());
        let p = parse_info(&l.replace("Playing", "Paused").replace("Off", "On")).unwrap();
        assert!(p.shuffle && p.status == "Paused");
        assert!(parse_info(&l.replace("Playing", "Stopped")).is_none());
        assert!(parse_info("curto").is_none());
    }

    #[test]
    fn layout_acompanha_largura_e_altura() {
        let a = Lay::new(540, 612);
        assert_eq!((a.w, a.h), (540.0, 612.0));
        assert!((a.cover - 115.3).abs() < 1.0, "o padrão mantém a capa de ~116 px: {}", a.cover);
        let alto = Lay::new(540, 800);
        assert!(alto.cover > a.cover && alto.eq_box_h > a.eq_box_h, "mais altura = capa e EQ maiores");
        // tudo cabe dentro da janela e na ordem certa, de qualquer tamanho permitido
        for (ww, hh) in [(MIN_W, MIN_H), (MAX_W, MAX_H), (540, 612), (700, 500), (420, 900)] {
            let l = Lay::new(ww, hh);
            assert!(l.prog_y < l.ctrl_y && l.ctrl_y < l.vol_y && l.vol_y < l.eq_head_y && l.eq_head_y < l.eq_pre_y && l.eq_pre_y < l.eq_box_y, "{ww}x{hh}");
            assert!(l.fad_top < l.fad_bot && l.fad_bot < l.eq_box_y + l.eq_box_h, "{ww}x{hh}");
            assert!(l.chip_y + 30.0 <= l.h + 40.0, "{ww}x{hh}: chips {} / altura {}", l.chip_y, l.h);
        }
        assert_eq!(Lay::new(1, 1).w, MIN_W as f64, "valores fora do limite são corrigidos");
        assert_eq!(Lay::new(99999, 99999).h, MAX_H as f64);
    }

    #[test]
    fn controles_alinhados() {
        assert!((ctrl_x(2) - w() / 2.0).abs() < 0.01);
        assert!(ctrl_x(0) > 0.0 && ctrl_x(4) < w());
    }
}
