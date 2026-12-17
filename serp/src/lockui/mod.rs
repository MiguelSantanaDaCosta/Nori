// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Tela de bloqueio própria do serp (relógio grande, data, avatar, campo de senha em pílula, chips de status e a iguana).
//! Tudo em Rust: x11rb (janelas, captura de teclado/mouse), xkbcommon (teclas e acentos), cairo+pango (desenho) e PAM por FFI.
//!
//! Segurança: a tela só assume o bloqueio DEPOIS de capturar teclado e mouse; antes disso o i3lock de cobertura (aberto pelo
//! `lock.rs`) continua bloqueando. Se qualquer coisa falhar o chamador abre um i3lock novo (plano B).
pub mod mascot;
pub mod pam;

use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::ffi::CString;
use std::path::PathBuf;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::wrapper::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use xkbcommon::xkb;

pub struct Opts {
    pub bg: Option<PathBuf>,
    pub pal: std::collections::HashMap<String, String>,
    pub font: String,
    pub time_size: f64,
    pub clock: bool,
    pub date: bool,
    pub mascot: bool,
    pub mascot_scale: f64,
    pub mascot_colors: String,
    pub screen_off: u32,
    /// duração do fade ao aparecer (a saída usa metade); 0 = sem fade
    pub fade_ms: f64,
    /// PID do i3lock de cobertura, encerrado quando esta tela assumir o bloqueio
    pub kill_pid: Option<u32>,
    /// só desenha (sem capturar teclado, sem PAM): capturas de tela e testes
    pub demo: bool,
    pub demo_seconds: f64,
    pub demo_typed: usize,
    /// a iguana dorme quando você fica parado e fica brava na senha errada
    pub moods: bool,
    pub sleep_after: u32,
    /// chip com a mídia tocando e chip com o NÚMERO de notificações que chegaram (nunca o conteúdo)
    pub media: bool,
    pub notif_count: bool,
    /// só para capturas de tela: força o humor ("sleep" ou "angry")
    pub demo_mood: Option<String>,
}

/// Dados dos chips, atualizados em segundo plano (os comandos externos não travam a tela).
#[derive(Default, Clone)]
struct Extras {
    media: Option<String>,
    notifs: u32,
}

/// "Artista — Título" para o chip; vazio quando nada está tocando (ou pausado sem título).
pub fn media_chip(status: &str, artist: &str, title: &str) -> Option<String> {
    let (st, a, t) = (status.trim(), artist.trim(), title.trim());
    if (st != "Playing" && st != "Paused") || t.is_empty() {
        return None;
    }
    let mut txt = if a.is_empty() { t.to_string() } else { format!("{a} — {t}") };
    if txt.chars().count() > 46 {
        txt = txt.chars().take(45).collect::<String>() + "…";
    }
    Some(format!("{}\u{1}{txt}", if st == "Paused" { "󰏤" } else { "󰎇" }))
}

/// `dunstctl count waiting` imprime só o número.
pub fn parse_count(out: &str) -> u32 {
    out.trim().parse().unwrap_or(0)
}

fn poll_extras(media: bool, notifs: bool, shared: std::sync::Arc<std::sync::Mutex<Extras>>) {
    // NORI_FAKE_EXTRAS="Artista|Título|3": valores de mentira, só para capturas de tela e testes
    if let Ok(f) = std::env::var("NORI_FAKE_EXTRAS") {
        let p: Vec<&str> = f.split('|').collect();
        if let Ok(mut g) = shared.lock() {
            *g = Extras { media: if media { media_chip("Playing", p.first().unwrap_or(&""), p.get(1).unwrap_or(&"")) } else { None }, notifs: if notifs { p.get(2).and_then(|n| n.parse().ok()).unwrap_or(0) } else { 0 } };
        }
        return;
    }
    std::thread::spawn(move || {
        loop {
            let mut e = Extras::default();
            if media {
                if let Ok(o) = Command::new("playerctl").args(["metadata", "--format", "{{status}}\u{1f}{{artist}}\u{1f}{{title}}"]).stderr(Stdio::null()).output() {
                    let t = String::from_utf8_lossy(&o.stdout).to_string();
                    let mut p = t.trim_end().split('\u{1f}');
                    e.media = media_chip(p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
                }
            }
            if notifs {
                if let Ok(o) = Command::new("dunstctl").args(["count", "waiting"]).stderr(Stdio::null()).output() {
                    e.notifs = parse_count(&String::from_utf8_lossy(&o.stdout));
                }
            }
            if let Ok(mut g) = shared.lock() {
                *g = e;
            }
            std::thread::sleep(Duration::from_millis(2500));
        }
    });
}

pub(crate) type Rgb = [f64; 3];
const AUTH_TIMEOUT: Duration = Duration::from_secs(12);
const FRAME: Duration = Duration::from_millis(50);

struct Pal {
    bg: Rgb,
    surface: Rgb,
    text: Rgb,
    subtext: Rgb,
    primary: Rgb,
    tertiary: Rgb,
    error: Rgb,
    on_primary: Rgb,
}

impl Pal {
    fn new(m: &std::collections::HashMap<String, String>) -> Self {
        let g = |k: &str, d: &str| {
            let c = mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
            [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
        };
        Self { bg: g("bg", "#181825"), surface: g("surface", "#313244"), text: g("text", "#cdd6f4"), subtext: g("subtext", "#a6adc8"), primary: g("primary", "#cba6f7"), tertiary: g("tertiary", "#a6e3a1"), error: g("error", "#f38ba8"), on_primary: g("on_primary", "#181825") }
    }
}

// ───────────────────────── geometria da interface (determinística) ─────────────────────────
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub sc: f64,
    pub cx: f64,
    pub date_y: f64,
    pub clock_y: f64,
    pub clock_size: f64,
    pub avatar_cy: f64,
    pub r: f64,
    pub pill: (f64, f64, f64, f64),
    pub chips_y: f64,
}

pub fn geo(w: f64, h: f64, time_size: f64, date: bool, clock: bool) -> Geo {
    let sc = h / 1080.0;
    let mut y = h * 0.15;
    let date_y = y;
    if date {
        y += 60.0 * sc;
    }
    let clock_y = y;
    let clock_size = time_size * sc;
    if clock {
        y += clock_size * 1.35;
    }
    let r = 52.0 * sc;
    let ay = y.max(h * 0.52) + 10.0 * sc;
    let (pw, ph) = (380.0 * sc, 58.0 * sc);
    Geo { sc, cx: w / 2.0, date_y, clock_y, clock_size, avatar_cy: ay + r, r, pill: (w / 2.0 - pw / 2.0, ay + 2.0 * r + 64.0 * sc, pw, ph), chips_y: h - 90.0 * sc }
}

// ───────────────────────── texto (pango) ─────────────────────────
pub(crate) fn layout(cr: &Context, text: &str, family: &str, px: f64, bold: bool) -> pango::Layout {
    let l = pangocairo::functions::create_layout(cr);
    let mut fd = pango::FontDescription::new();
    fd.set_family(family);
    fd.set_absolute_size(px * pango::SCALE as f64);
    if bold {
        fd.set_weight(pango::Weight::Bold);
    }
    l.set_font_description(Some(&fd));
    l.set_text(text);
    l
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Anchor {
    Center,
    Left,
    Right,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn text_at(cr: &Context, text: &str, family: &str, x: f64, y: f64, px: f64, col: Rgb, alpha: f64, bold: bool, anchor: Anchor, shadow: bool) -> (f64, f64) {
    let l = layout(cr, text, family, px, bold);
    let (w, h) = l.pixel_size();
    let (w, h) = (w as f64, h as f64);
    let x = match anchor {
        Anchor::Center => x - w / 2.0,
        Anchor::Left => x,
        Anchor::Right => x - w,
    };
    if shadow {
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.45 * alpha);
        cr.move_to(x + 2.0, y + 3.0);
        pangocairo::functions::show_layout(cr, &l);
    }
    cr.set_source_rgba(col[0], col[1], col[2], alpha);
    cr.move_to(x, y);
    pangocairo::functions::show_layout(cr, &l);
    (w, h)
}

pub(crate) fn rrect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(h / 2.0).min(w / 2.0);
    use std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * PI / 2.0);
    cr.close_path();
}

pub(crate) fn strftime(fmt: &str) -> String {
    let Ok(f) = CString::new(fmt) else { return String::new() };
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        let mut buf = [0u8; 160];
        let n = libc::strftime(buf.as_mut_ptr() as *mut libc::c_char, buf.len(), f.as_ptr(), &tm);
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }
}

pub(crate) fn date_text() -> String {
    let lang = std::env::var("LC_TIME").or_else(|_| std::env::var("LC_ALL")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
    let fmt = crate::lock::date_format(&lang).trim_start_matches("--date-str=").to_string();
    let s = strftime(&fmt);
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

fn battery() -> Option<(u32, bool)> {
    for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        if e.file_name().to_string_lossy().starts_with("BAT") {
            let d = e.path();
            let cap = std::fs::read_to_string(d.join("capacity")).ok()?.trim().parse().ok()?;
            let st = std::fs::read_to_string(d.join("status")).unwrap_or_default();
            return Some((cap, matches!(st.trim(), "Charging" | "Full")));
        }
    }
    None
}

/// Layout/teclado do X, lido do setxkbmap (o mesmo que o usuário usa fora do bloqueio).
#[derive(Default, Clone)]
pub(crate) struct KbNames {
    pub(crate) rules: String,
    pub(crate) model: String,
    pub(crate) layout: String,
    pub(crate) variant: String,
    pub(crate) options: String,
}

pub(crate) fn kb_names() -> KbNames {
    let mut k = KbNames::default();
    if let Ok(o) = Command::new("setxkbmap").arg("-query").output() {
        for l in String::from_utf8_lossy(&o.stdout).lines() {
            if let Some((a, b)) = l.split_once(':') {
                let b = b.trim().to_string();
                match a.trim() {
                    "rules" => k.rules = b,
                    "model" => k.model = b,
                    "layout" => k.layout = b,
                    "variant" => k.variant = b,
                    "options" => k.options = b,
                    _ => {}
                }
            }
        }
    }
    k
}

// ───────────────────────── monitores ─────────────────────────
struct Mon {
    win: Window,
    gc: Gcontext,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    primary: bool,
    frame: std::cell::RefCell<ImageSurface>,
    bg: ImageSurface,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn union(self, o: Rect) -> Rect {
        let (x0, y0) = (self.x.min(o.x), self.y.min(o.y));
        let (x1, y1) = ((self.x + self.w).max(o.x + o.w), (self.y + self.h).max(o.y + o.h));
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }
    fn clip(self, bounds: Rect) -> Option<Rect> {
        let (x0, y0) = (self.x.max(bounds.x), self.y.max(bounds.y));
        let (x1, y1) = ((self.x + self.w).min(bounds.x + bounds.w), (self.y + self.h).min(bounds.y + bounds.h));
        (x1 > x0 && y1 > y0).then_some(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
    }
}

fn load_png(p: &std::path::Path) -> Option<ImageSurface> {
    ImageSurface::create_from_png(&mut std::fs::File::open(p).ok()?).ok()
}

fn make_bg(img: Option<&ImageSurface>, w: i32, h: i32, fallback: Rgb) -> ImageSurface {
    let s = ImageSurface::create(Format::Rgb24, w, h).expect("surface");
    {
        let cr = Context::new(&s).expect("cairo");
        cr.set_source_rgb(fallback[0], fallback[1], fallback[2]);
        let _ = cr.paint();
        if let Some(im) = img {
            let (iw, ih) = (im.width() as f64, im.height() as f64);
            let k = (w as f64 / iw).max(h as f64 / ih);
            cr.translate((w as f64 - iw * k) / 2.0, (h as f64 - ih * k) / 2.0);
            cr.scale(k, k);
            let _ = cr.set_source_surface(im, 0.0, 0.0);
            let _ = cr.paint();
        }
    }
    s
}

/// Envia o retângulo `r` da superfície para a janela/pixmap (em pedaços que cabem em uma requisição X).
fn put_rect(conn: &RustConnection, drawable: Drawable, gc: Gcontext, surf: &mut ImageSurface, r: Rect) -> Result<()> {
    let (x, y, w, h) = (r.x as i32, r.y as i32, r.w as i32, r.h as i32);
    if w <= 0 || h <= 0 {
        return Ok(());
    }
    surf.flush();
    let stride = surf.stride() as usize;
    let data = surf.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
    let maxlen = conn.maximum_request_bytes().saturating_sub(64);
    let row_bytes = w as usize * 4;
    let rows_per = (maxlen / row_bytes).max(1);
    let depth = conn.setup().roots[0].root_depth;
    let mut row = 0usize;
    while row < h as usize {
        let n = rows_per.min(h as usize - row);
        let mut buf = Vec::with_capacity(n * row_bytes);
        for i in 0..n {
            let off = (y as usize + row + i) * stride + x as usize * 4;
            buf.extend_from_slice(&data[off..off + row_bytes]);
        }
        conn.put_image(ImageFormat::Z_PIXMAP, drawable, gc, w as u16, n as u16, x as i16, (y as usize + row) as i16, 0, depth, &buf)?;
        row += n;
    }
    Ok(())
}

// ───────────────────────── estado da interface ─────────────────────────
struct Ui {
    pw: Vec<u8>,
    typed: usize,
    busy: bool,
    wrong: f64,
    shake: f64,
    msg: String,
    tries: u32,
    cooldown: f64,
    caps: bool,
}

impl Ui {
    fn push(&mut self, s: &str) {
        self.pw.extend_from_slice(s.as_bytes());
        self.typed = String::from_utf8_lossy(&self.pw).chars().count();
    }
    fn pop(&mut self) {
        if let Ok(mut s) = String::from_utf8(std::mem::take(&mut self.pw)) {
            s.pop();
            self.pw = s.into_bytes();
        }
        self.typed = String::from_utf8_lossy(&self.pw).chars().count();
    }
    fn clear(&mut self) {
        self.pw.fill(0);
        self.pw.clear();
        self.typed = 0;
    }
}

/// O que uma tecla faz no campo de senha (separado do X para poder testar).
#[derive(Debug, PartialEq)]
enum Act {
    Submit,
    Clear,
    Back,
    Text(String),
    Ignore,
}

fn classify(sym: u32, utf8: &str, ctrl: bool) -> Act {
    use xkbcommon::xkb::keysyms as k;
    match sym {
        k::KEY_Return | k::KEY_KP_Enter => Act::Submit,
        k::KEY_Escape => Act::Clear,
        k::KEY_BackSpace => Act::Back,
        k::KEY_u | k::KEY_U if ctrl => Act::Clear,
        _ => {
            if ctrl || utf8.is_empty() || utf8.chars().any(|c| c.is_control()) { Act::Ignore } else { Act::Text(utf8.to_string()) }
        }
    }
}

struct App<'a> {
    o: &'a Opts,
    conn: RustConnection,
    root: Window,
    opacity_atom: Atom,
    mons: Vec<Mon>,
    rx0: i32,
    ry0: i32,
    rw: f64,
    rh: f64,
    pal: Pal,
    colors: mascot::Colors,
    iguana: Option<mascot::Iguana>,
    ui: Ui,
    avatar: Option<ImageSurface>,
    user: String,
    bat: Option<(u32, bool)>,
    layout_name: String,
    xstate: xkb::State,
    compose: Option<xkb::compose::State>,
    auth: Option<(Child, Instant)>,
    /// plano B da verificação (thread), usado se o processo filho não puder ser aberto
    auth_thread: Option<(std::sync::mpsc::Receiver<bool>, Instant)>,
    /// falhas INTERNAS seguidas (não é senha errada): depois de 3 a tela entrega o bloqueio ao i3lock
    internal_fails: u32,
    last_input: Instant,
    extras: std::sync::Arc<std::sync::Mutex<Extras>>,
    screen_off: bool,
    dunst_was: Option<bool>,
    minute: String,
}

impl<'a> App<'a> {
    fn put(&self, m: &Mon, r: Rect) -> Result<()> {
        put_rect(&self.conn, m.win, m.gc, &mut m.frame.borrow_mut(), r)
    }

    /// Compõe e envia só a região `dirty` (em coordenadas da tela virtual) de cada monitor.
    fn paint(&self, dirty: Rect, ui_too: bool, alpha: f64) -> Result<()> {
        for m in &self.mons {
            let mrect = Rect { x: (m.x - self.rx0) as f64, y: (m.y - self.ry0) as f64, w: m.w as f64, h: m.h as f64 };
            let Some(d) = dirty.clip(mrect) else { continue };
            let local = Rect { x: d.x - mrect.x, y: d.y - mrect.y, w: d.w, h: d.h };
            {
                let cr = Context::new(&*m.frame.borrow()).map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
                cr.rectangle(local.x, local.y, local.w, local.h);
                cr.clip();
                let _ = cr.set_source_surface(&m.bg, 0.0, 0.0);
                let _ = cr.paint();
                let fading = alpha < 0.999;
                if fading {
                    cr.push_group();
                }
                if let Some(ig) = &self.iguana {
                    cr.save().ok();
                    cr.translate(-mrect.x, -mrect.y);
                    ig.draw(&cr, &self.colors);
                    cr.restore().ok();
                }
                if m.primary && ui_too {
                    self.draw_ui(&cr, m.w as f64, m.h as f64);
                }
                if let Some(ig) = &self.iguana {
                    cr.save().ok();
                    cr.translate(-mrect.x, -mrect.y);
                    ig.draw_zzz(&cr, &self.colors); // por cima da interface
                    cr.restore().ok();
                }
                if fading {
                    let _ = cr.pop_group_to_source();
                    let _ = cr.paint_with_alpha(alpha.max(0.0));
                }
            }
            self.put(m, local)?;
        }
        self.conn.flush()?;
        Ok(())
    }

    fn draw_ui(&self, cr: &Context, w: f64, h: f64) {
        let o = self.o;
        let g = geo(w, h, o.time_size, o.date, o.clock);
        let (sc, cx) = (g.sc, g.cx);
        let p = &self.pal;
        let font = o.font.as_str();
        if o.date {
            text_at(cr, &date_text(), font, cx, g.date_y, 34.0 * sc, p.text, 1.0, true, Anchor::Center, true);
        }
        if o.clock {
            let size = g.clock_size;
            let (hh, mm) = (strftime("%H"), strftime("%M"));
            let wh = layout(cr, &hh, font, size, true).pixel_size().0 as f64;
            let wm = layout(cr, &mm, font, size, true).pixel_size().0 as f64;
            let wc = layout(cr, ":", font, size * 0.7, true).pixel_size().0 as f64 + 24.0 * sc;
            let x0 = cx - (wh + wc + wm) / 2.0;
            let white = [1.0, 1.0, 1.0];
            for (txt, xx, sz, col, a) in [(hh.as_str(), x0, size, white, 1.0), (":", x0 + wh + 12.0 * sc, size * 0.7, p.primary, 0.9), (mm.as_str(), x0 + wh + wc, size, white, 1.0)] {
                text_at(cr, txt, font, xx, g.clock_y + (size - sz) * 0.35, sz, col, a, true, Anchor::Left, true);
            }
        }
        // avatar
        let (r, ay) = (g.r, g.avatar_cy - g.r);
        cr.save().ok();
        cr.new_path();
        cr.arc(cx, ay + r, r, 0.0, std::f64::consts::TAU);
        cr.set_source_rgba(p.surface[0], p.surface[1], p.surface[2], 0.85);
        let _ = cr.fill_preserve();
        cr.clip();
        if let Some(av) = &self.avatar {
            let k = 2.0 * r / av.width() as f64;
            cr.translate(cx - r, ay);
            cr.scale(k, k);
            let _ = cr.set_source_surface(av, 0.0, 0.0);
            let _ = cr.paint();
            cr.restore().ok();
        } else {
            cr.restore().ok();
            cr.new_path();
            cr.arc(cx, ay + r, r, 0.0, std::f64::consts::TAU);
            cr.set_source_rgba(p.primary[0], p.primary[1], p.primary[2], 0.9);
            let _ = cr.fill();
            let ini = self.user.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
            text_at(cr, &ini, font, cx, ay + r - 30.0 * sc, 56.0 * sc, p.on_primary, 1.0, true, Anchor::Center, false);
        }
        cr.new_path();
        cr.arc(cx, ay + r, r + 3.0 * sc, 0.0, std::f64::consts::TAU);
        cr.set_source_rgba(p.primary[0], p.primary[1], p.primary[2], 0.8);
        cr.set_line_width(3.0 * sc);
        let _ = cr.stroke();
        text_at(cr, &self.user, font, cx, ay + 2.0 * r + 16.0 * sc, 24.0 * sc, p.text, 1.0, true, Anchor::Center, true);
        // campo de senha
        let (_, py, pw_w, pw_h) = g.pill;
        let shake = if self.ui.shake > 0.0 { (self.ui.shake * 40.0).sin() * 14.0 * sc * (self.ui.shake * 3.0).min(1.0) } else { 0.0 };
        let px = cx - pw_w / 2.0 + shake;
        let wrong = self.ui.wrong > 0.0;
        rrect(cr, px, py, pw_w, pw_h, pw_h);
        cr.set_source_rgba(p.surface[0], p.surface[1], p.surface[2], 0.62);
        let _ = cr.fill_preserve();
        let edge = if wrong { p.error } else { p.primary };
        cr.set_source_rgba(edge[0], edge[1], edge[2], if self.ui.typed > 0 || wrong { 0.9 } else { 0.45 });
        cr.set_line_width(2.0 * sc);
        let _ = cr.stroke();
        text_at(cr, "󰌾", "Symbols Nerd Font Mono", px + 34.0 * sc, py + pw_h / 2.0 - 14.0 * sc, 24.0 * sc, edge, 1.0, false, Anchor::Center, false);
        let mid = py + pw_h / 2.0 - 11.0 * sc;
        if self.ui.busy {
            let dots = ".".repeat(1 + (self.last_input.elapsed().as_millis() / 300) as usize % 3);
            text_at(cr, &format!("verificando{dots}"), font, cx + shake, mid, 20.0 * sc, p.subtext, 1.0, false, Anchor::Center, false);
        } else if self.ui.typed == 0 {
            text_at(cr, "Digite a senha", font, cx + shake, mid, 20.0 * sc, p.subtext, 0.7, false, Anchor::Center, false);
        } else {
            let shown = self.ui.typed.min(22);
            let step = 22.0 * sc;
            let x = cx + shake - (shown as f64 - 1.0) * step / 2.0;
            for i in 0..shown {
                cr.new_path();
                cr.arc(x + i as f64 * step, py + pw_h / 2.0, 6.0 * sc, 0.0, std::f64::consts::TAU);
                cr.set_source_rgba(p.primary[0], p.primary[1], p.primary[2], 1.0);
                let _ = cr.fill();
            }
        }
        if self.ui.caps {
            text_at(cr, "CAPS", font, px + pw_w - 26.0 * sc, py + pw_h / 2.0 - 9.0 * sc, 15.0 * sc, p.tertiary, 1.0, true, Anchor::Right, false);
        }
        if !self.ui.msg.is_empty() {
            let col = if wrong { p.error } else { p.subtext };
            text_at(cr, &self.ui.msg, font, cx, py + pw_h + 18.0 * sc, 20.0 * sc, col, if wrong { 1.0 } else { 0.8 }, false, Anchor::Center, false);
        }
        // chips de status
        let mut chips: Vec<(&str, String)> = vec![];
        if let Some((c, ch)) = self.bat {
            chips.push((if ch { "󰂄" } else { "󰁹" }, format!("{c}%")));
        }
        if !self.layout_name.is_empty() {
            chips.push(("󰌌", self.layout_name.clone()));
        }
        let ex = self.extras.lock().map(|g| g.clone()).unwrap_or_default();
        if ex.notifs > 0 {
            chips.push(("󰂚", format!("{}", ex.notifs)));
        }
        if let Some(m) = &ex.media {
            if let Some((ic, txt)) = m.split_once('\u{1}') {
                chips.push((if ic == "󰏤" { "󰏤" } else { "󰎇" }, txt.to_string()));
            }
        }
        if !chips.is_empty() {
            let widths: Vec<f64> = chips.iter().map(|(i, t)| layout(cr, i, "Symbols Nerd Font Mono", 18.0 * sc, false).pixel_size().0 as f64 + 10.0 * sc + layout(cr, t, font, 18.0 * sc, false).pixel_size().0 as f64 + 36.0 * sc).collect();
            let total: f64 = widths.iter().sum::<f64>() + 12.0 * sc * (widths.len() as f64 - 1.0);
            let mut x = cx - total / 2.0;
            for ((icon, txt), cw) in chips.iter().zip(widths) {
                rrect(cr, x, g.chips_y, cw, 40.0 * sc, 40.0 * sc);
                cr.set_source_rgba(p.surface[0], p.surface[1], p.surface[2], 0.6);
                let _ = cr.fill();
                let iw = text_at(cr, icon, "Symbols Nerd Font Mono", x + 18.0 * sc, g.chips_y + 8.0 * sc, 18.0 * sc, p.text, 1.0, false, Anchor::Left, false).0;
                text_at(cr, txt, font, x + 18.0 * sc + iw + 10.0 * sc, g.chips_y + 8.0 * sc, 18.0 * sc, p.text, 1.0, false, Anchor::Left, false);
                x += cw + 12.0 * sc;
            }
        }
    }

    /// Opacidade da janela (0..1) via `_NET_WM_WINDOW_OPACITY`: o picom a respeita; sem compositor, nada acontece.
    fn set_opacity(&self, a: f64) {
        let v = (a.clamp(0.0, 1.0) * u32::MAX as f64) as u32;
        for m in &self.mons {
            let _ = self.conn.change_property32(PropMode::REPLACE, m.win, self.opacity_atom, AtomEnum::CARDINAL, &[v]);
        }
        let _ = self.conn.flush();
    }

    fn full(&self) -> Rect {
        Rect { x: 0.0, y: 0.0, w: self.rw, h: self.rh }
    }

    fn primary_rect(&self) -> Rect {
        let m = self.mons.iter().find(|m| m.primary).unwrap_or(&self.mons[0]);
        Rect { x: (m.x - self.rx0) as f64, y: (m.y - self.ry0) as f64, w: m.w as f64, h: m.h as f64 }
    }

    fn pill_virtual(&self) -> (f64, f64, f64, f64) {
        let pr = self.primary_rect();
        let g = geo(pr.w, pr.h, self.o.time_size, self.o.date, self.o.clock);
        (g.pill.0 + pr.x, g.pill.1 + pr.y, g.pill.2, g.pill.3)
    }

    fn touch(&mut self) {
        self.last_input = Instant::now();
        self.screen_off = false;
    }

    fn submit(&mut self) {
        if self.ui.typed == 0 || self.ui.busy || self.ui.cooldown > 0.0 {
            return;
        }
        self.ui.msg.clear();
        if self.o.demo {
            self.ui.busy = true;
            self.auth = None;
            self.ui.wrong = 0.0;
            return;
        }
        let mut pw = String::from_utf8_lossy(&self.ui.pw).to_string();
        match pam::spawn_check(&pw) {
            Ok(c) => {
                pam::wipe(&mut pw);
                self.auth = Some((c, Instant::now()));
                self.ui.busy = true;
                log_line("verificando a senha (processo filho)");
            }
            Err(e) => {
                // não conseguiu abrir o processo filho: confere aqui mesmo, numa thread, em vez de recusar a senha
                log_line(&format!("falha ao abrir o processo filho ({e}); usando a thread"));
                self.auth_thread = Some((pam::spawn_thread_check(pw), Instant::now()));
                self.ui.busy = true;
            }
        }
    }

    fn auth_failed(&mut self, why: &str) {
        if self.o.moods {
            if let Some(ig) = &mut self.iguana {
                ig.anger();
            }
        }
        self.ui.busy = false;
        self.ui.tries += 1;
        self.ui.wrong = 1.0;
        self.ui.shake = 0.6;
        self.ui.msg = why.to_string();
        self.ui.clear();
        if self.ui.tries >= 3 {
            self.ui.cooldown = 3.0 * (self.ui.tries - 2).min(5) as f64;
            self.ui.msg = format!("{why} · aguarde {} s", self.ui.cooldown as u32);
        }
    }

    fn key(&mut self, kc: u32, press: bool) -> bool {
        let code = xkb::Keycode::new(kc);
        let mut done = false;
        if press {
            let sym = self.xstate.key_get_one_sym(code);
            let mut utf8 = self.xstate.key_get_utf8(code);
            let mut handled_compose = false;
            if let Some(c) = &mut self.compose {
                c.feed(sym);
                match c.status() {
                    xkb::compose::Status::Composing => {
                        handled_compose = true;
                        utf8.clear();
                    }
                    xkb::compose::Status::Composed => {
                        utf8 = c.utf8().unwrap_or_default();
                        c.reset();
                    }
                    xkb::compose::Status::Cancelled => {
                        c.reset();
                        handled_compose = true;
                        utf8.clear();
                    }
                    xkb::compose::Status::Nothing => {}
                }
            }
            let ctrl = self.xstate.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
            if !handled_compose {
                match classify(sym.raw(), &utf8, ctrl) {
                    Act::Submit => self.submit(),
                    Act::Clear if !self.ui.busy => {
                        self.ui.clear();
                        self.ui.msg.clear();
                    }
                    Act::Back if !self.ui.busy && self.ui.cooldown <= 0.0 => self.ui.pop(),
                    Act::Text(t) if !self.ui.busy && self.ui.cooldown <= 0.0 => {
                        self.ui.wrong = 0.0;
                        if !self.ui.msg.starts_with("verif") {
                            self.ui.msg.clear();
                        }
                        self.ui.push(&t);
                    }
                    _ => {}
                }
                done = true;
            }
        }
        self.xstate.update_key(code, if press { xkb::KeyDirection::Down } else { xkb::KeyDirection::Up });
        self.ui.caps = self.xstate.mod_name_is_active(xkb::MOD_NAME_CAPS, xkb::STATE_MODS_EFFECTIVE);
        done
    }
}

fn dunst_pause(pause: bool) -> Option<bool> {
    let was = Command::new("dunstctl").arg("is-paused").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true");
    let _ = Command::new("dunstctl").args(["set-paused", if pause { "true" } else { "false" }]).stderr(Stdio::null()).status();
    was
}

/// Registro de diagnóstico (nunca com senha): ~/.cache/bspwm-serp/lock.log, cortado em ~64 KB.
fn log_line(msg: &str) {
    let p = crate::paths::cache_dir().join("lock.log");
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    if std::fs::metadata(&p).map(|m| m.len() > 65_536).unwrap_or(false) {
        let _ = std::fs::remove_file(&p);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{} {msg}", strftime("%F %T"));
    }
}

/// Executa a tela de bloqueio. `Ok` = desbloqueado (ou fim da demonstração).
pub fn run(o: &Opts) -> Result<()> {
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if !o.demo && !pam::ready() {
        bail!("PAM indisponível: não vou assumir o bloqueio");
    }
    let (conn, sn) = RustConnection::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let pal = Pal::new(&o.pal);

    // monitores (RandR 1.5); sem isso, a tela inteira
    let mut geos: Vec<(i32, i32, u32, u32, bool)> = vec![];
    if let Ok(cookie) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = cookie.reply() {
            for m in r.monitors {
                geos.push((m.x as i32, m.y as i32, m.width as u32, m.height as u32, m.primary));
            }
        }
    }
    if geos.is_empty() {
        geos.push((0, 0, screen.width_in_pixels as u32, screen.height_in_pixels as u32, true));
    }
    if !geos.iter().any(|g| g.4) {
        geos[0].4 = true;
    }
    let (rx0, ry0) = (geos.iter().map(|g| g.0).min().unwrap(), geos.iter().map(|g| g.1).min().unwrap());
    let rw = geos.iter().map(|g| g.0 + g.2 as i32).max().unwrap() - rx0;
    let rh = geos.iter().map(|g| g.1 + g.3 as i32).max().unwrap() - ry0;

    let wall = o.bg.as_deref().and_then(load_png);
    // fundo sólido do tamanho da tela inteira, por baixo das janelas dos monitores: cobre o desktop já no primeiro instante (mesmo com
    // fade) e também um monitor plugado durante o bloqueio (o tamanho é reajustado no laço principal)
    let backdrop = if o.demo {
        None
    } else {
        let b = conn.generate_id()?;
        let px = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        let col = (px(pal.bg[0]) << 16) | (px(pal.bg[1]) << 8) | px(pal.bg[2]);
        conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, b, root, 0, 0, screen.width_in_pixels, screen.height_in_pixels, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().override_redirect(1).background_pixel(col))?;
        conn.change_property8(PropMode::REPLACE, b, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-lock-backdrop\0SerpLock\0")?;
        conn.map_window(b)?;
        Some(b)
    };
    let mut mons = vec![];
    for (x, y, w, h, primary) in geos {
        let mut bgs = make_bg(wall.as_ref(), w as i32, h as i32, pal.bg);
        let pm = conn.generate_id()?;
        conn.create_pixmap(screen.root_depth, pm, root, w as u16, h as u16)?;
        let pgc = conn.generate_id()?;
        conn.create_gc(pgc, pm, &CreateGCAux::new())?;
        put_rect(&conn, pm, pgc, &mut bgs, Rect { x: 0.0, y: 0.0, w: w as f64, h: h as f64 })?;
        let win = conn.generate_id()?;
        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            win,
            root,
            x as i16,
            y as i16,
            w as u16,
            h as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().override_redirect(1).background_pixmap(pm).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
        )?;
        conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-lock\0SerpLock\0")?;
        conn.free_pixmap(pm)?;
        conn.free_gc(pgc)?;
        let gc = conn.generate_id()?;
        conn.create_gc(gc, win, &CreateGCAux::new())?;
        mons.push(Mon {
            win,
            gc,
            x,
            y,
            w,
            h,
            primary,
            frame: std::cell::RefCell::new(ImageSurface::create(Format::Rgb24, w as i32, h as i32)?),
            bg: bgs,
        });
    }
    // com fade, as janelas nascem transparentes (o picom respeita a opacidade do cliente) e aparecem aos poucos
    let opacity_atom = conn.intern_atom(false, b"_NET_WM_WINDOW_OPACITY")?.reply()?.atom;
    if o.fade_ms > 0.0 {
        for m in &mons {
            conn.change_property32(PropMode::REPLACE, m.win, opacity_atom, AtomEnum::CARDINAL, &[0u32])?;
        }
    }
    for m in &mons {
        conn.map_window(m.win)?;
    }
    conn.flush()?;

    // teclado: o mesmo layout do X (setxkbmap) + compose para acentos/teclas mortas
    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let kn = kb_names();
    let keymap = xkb::Keymap::new_from_names(&ctx, &kn.rules, &kn.model, &kn.layout, &kn.variant, if kn.options.is_empty() { None } else { Some(kn.options.clone()) }, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .or_else(|| xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS))
        .context("não consegui montar o mapa de teclas (xkb)")?;
    let xstate = xkb::State::new(&keymap);
    let locale = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_CTYPE")).or_else(|_| std::env::var("LANG")).unwrap_or_else(|_| "C".into());
    let compose = xkb::compose::Table::new_from_locale(&ctx, std::ffi::OsStr::new(&locale), xkb::compose::COMPILE_NO_FLAGS).ok().map(|t| xkb::compose::State::new(&t, xkb::compose::STATE_NO_FLAGS));

    let user = pam::current_user();
    let avatar = [dirs::home_dir().map(|h| h.join(".face")), dirs::home_dir().map(|h| h.join(".face.icon"))].into_iter().flatten().find_map(|p| load_png(&p));
    let primary_geo = mons.iter().find(|m| m.primary).map(|m| m.h).unwrap_or(1080) as f64;
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let colors = if o.mascot_colors == "tema" { mascot::Colors::tema(&|k| o.pal.get(k).cloned()) } else { mascot::Colors::albina() };
    let mut app = App {
        o,
        opacity_atom,
        conn,
        root,
        mons,
        rx0,
        ry0,
        rw: rw as f64,
        rh: rh as f64,
        pal,
        colors,
        iguana: o.mascot.then(|| mascot::Iguana::new(rw as f64, rh as f64, (o.mascot_scale / 100.0).max(0.4) * primary_geo / 1080.0, seed)),
        ui: Ui { pw: vec![], typed: 0, busy: false, wrong: 0.0, shake: 0.0, msg: String::new(), tries: 0, cooldown: 0.0, caps: false },
        avatar,
        user,
        bat: battery(),
        layout_name: kn.layout.split(',').next().unwrap_or("").to_uppercase(),
        xstate,
        compose,
        auth: None,
        auth_thread: None,
        internal_fails: 0,
        last_input: Instant::now(),
        extras: std::sync::Arc::new(std::sync::Mutex::new(Extras::default())),
        screen_off: false,
        dunst_was: None,
        minute: strftime("%H:%M"),
    };
    if o.demo {
        app.ui.typed = o.demo_typed;
    }
    if o.media || o.notif_count {
        poll_extras(o.media, o.notif_count, app.extras.clone());
    }

    let a0 = if o.fade_ms > 0.0 { 0.0 } else { 1.0 };
    // captura: só depois disto a cobertura (i3lock) cai
    if !o.demo {
        let blank = {
            let pm = app.conn.generate_id()?;
            app.conn.create_pixmap(1, pm, root, 1, 1)?;
            let cur = app.conn.generate_id()?;
            app.conn.create_cursor(cur, pm, pm, 0, 0, 0, 0, 0, 0, 0, 0)?;
            cur
        };
        let w0 = app.mons.iter().find(|m| m.primary).unwrap().win;
        let mut got = false;
        for _ in 0..150 {
            let k = app.conn.grab_keyboard(false, w0, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?.reply()?.status;
            if k == GrabStatus::SUCCESS {
                let p = app.conn.grab_pointer(false, w0, EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, blank, x11rb::CURRENT_TIME)?.reply()?.status;
                if p == GrabStatus::SUCCESS {
                    got = true;
                    break;
                }
                app.conn.ungrab_keyboard(x11rb::CURRENT_TIME)?;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if !got {
            bail!("não consegui capturar o teclado/mouse");
        }
        // primeiro quadro completo ANTES de derrubar a cobertura (sem piscar)
        app.paint(app.full(), true, a0)?;
        // com o teclado capturado e o primeiro quadro na tela, o sistema já pode suspender (xss-lock -l espera por este fd)
        crate::lock::release_sleep_lock();
        if !o.demo {
            std::thread::spawn(|| crate::sound::event("lock"));
        }
        if let Some(pid) = o.kill_pid {
            unsafe {
                libc::kill(pid as i32, libc::SIGTERM);
            }
        }
        app.dunst_was = dunst_pause(true);
        app.touch();
    }
    app.paint(app.full(), true, a0)?;
    let fade_t0 = Instant::now();
    let mut last_geo = Instant::now();
    let mut closing: Option<Instant> = None;
    let mut last_win_a = -1.0f64;

    let mut reap = if o.demo { None } else { o.kill_pid };
    let start = Instant::now();
    let mut next = Instant::now();
    let mut last_tick = Instant::now();
    let mut last_raise = Instant::now();
    let mut last_bbox: Option<Rect> = None;
    let mut ui_dirty = true;
    let result: Result<()> = loop {
        // eventos
        let mut full_redraw = false;
        while let Some(ev) = app.conn.poll_for_event()? {
            match ev {
                Event::KeyPress(_) if closing.is_some() => {}
                Event::KeyPress(e) => {
                    app.touch();
                    app.key(e.detail as u32, true);
                    ui_dirty = true;
                }
                Event::KeyRelease(e) => {
                    app.key(e.detail as u32, false);
                }
                Event::MotionNotify(_) | Event::ButtonPress(_) => app.touch(),
                Event::Expose(_) => full_redraw = true,
                _ => {}
            }
        }
        // resultado da autenticação: certa, errada (o PAM recusou) ou falha INTERNA (o verificador nem rodou direito)
        enum AuthRes {
            Ok,
            Wrong,
            Internal(String),
        }
        let mut res: Option<(AuthRes, bool)> = None; // (resultado, veio da thread?)
        if let Some((child, t0)) = &mut app.auth {
            match child.try_wait() {
                Ok(Some(st)) => {
                    res = Some((
                        match st.code() {
                            Some(0) => AuthRes::Ok,
                            Some(1) => AuthRes::Wrong,
                            c => AuthRes::Internal(format!("o verificador saiu com {c:?}")),
                        },
                        false,
                    ))
                }
                Ok(None) if t0.elapsed() > AUTH_TIMEOUT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    res = Some((AuthRes::Internal("tempo esgotado".into()), false));
                }
                Err(e) => res = Some((AuthRes::Internal(format!("{e}")), false)),
                _ => {}
            }
            if res.is_some() {
                app.auth = None;
            }
        }
        if let Some((rx, t0)) = &app.auth_thread {
            match rx.try_recv() {
                Ok(true) => res = Some((AuthRes::Ok, true)),
                Ok(false) => res = Some((AuthRes::Wrong, true)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => res = Some((AuthRes::Internal("thread caiu".into()), true)),
                Err(std::sync::mpsc::TryRecvError::Empty) if t0.elapsed() > AUTH_TIMEOUT => res = Some((AuthRes::Internal("tempo esgotado".into()), true)),
                _ => {}
            }
            if res.is_some() {
                app.auth_thread = None;
            }
        }
        match res {
            Some((AuthRes::Ok, _)) => {
                log_line("senha aceita: desbloqueando");
                if !o.demo {
                    crate::sound::event("unlock"); // o player continua tocando depois que o bloqueio fecha
                }
                app.internal_fails = 0;
                app.ui.clear();
                if o.fade_ms > 0.0 && !o.demo {
                    // já autenticou: devolve o teclado/mouse e esmaece a interface antes de fechar
                    closing = Some(Instant::now());
                    let _ = app.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
                    let _ = app.conn.ungrab_pointer(x11rb::CURRENT_TIME);
                    ui_dirty = true;
                } else {
                    break Ok(());
                }
                continue;
            }
            Some((AuthRes::Wrong, _)) => {
                log_line("senha recusada pelo PAM");
                if !o.demo {
                    std::thread::spawn(|| crate::sound::event("wrong_password"));
                }
                app.internal_fails = 0;
                app.auth_failed("Senha incorreta");
                ui_dirty = true;
            }
            Some((AuthRes::Internal(why), from_thread)) => {
                log_line(&format!("FALHA INTERNA na verificação ({why}){}", if from_thread { " [thread]" } else { "" }));
                app.internal_fails += 1;
                if app.internal_fails >= 3 {
                    // o verificador não funciona: não prende você aqui; o i3lock (que tem o PAM dele) assume o bloqueio
                    break Err(anyhow::anyhow!("a verificação de senha falhou {} vezes seguidas ({why})", app.internal_fails));
                }
                if !from_thread {
                    // primeira tentativa por outro caminho, com a MESMA senha digitada
                    let pw = String::from_utf8_lossy(&app.ui.pw).to_string();
                    app.auth_thread = Some((pam::spawn_thread_check(pw), Instant::now()));
                } else {
                    app.auth_failed("Erro ao verificar — tente de novo");
                    ui_dirty = true;
                }
            }
            None => {}
        }
        if o.demo && o.demo_seconds > 0.0 && start.elapsed().as_secs_f64() > o.demo_seconds {
            break Ok(());
        }
        if o.demo && app.ui.busy && app.auth.is_none() && last_input_ms(&app) > 700 {
            app.auth_failed("Senha incorreta");
            ui_dirty = true;
        }
        if Instant::now() >= next {
            next += FRAME;
            if next < Instant::now() {
                next = Instant::now() + FRAME;
            }
            let dt = last_tick.elapsed().as_secs_f64().min(0.2);
            last_tick = Instant::now();
            let anim = app.ui.busy || app.ui.wrong > 0.0 || app.ui.shake > 0.0 || app.ui.cooldown > 0.0;
            app.ui.wrong = (app.ui.wrong - dt * 0.4).max(0.0);
            app.ui.shake = (app.ui.shake - dt).max(0.0);
            app.ui.cooldown = (app.ui.cooldown - dt).max(0.0);
            if app.ui.cooldown == 0.0 && app.ui.msg.starts_with("Senha incorreta · aguarde") {
                app.ui.msg.clear();
                ui_dirty = true;
            }
            let min = strftime("%H:%M");
            if min != app.minute {
                app.minute = min;
                ui_dirty = true;
            }
            let pill = app.pill_virtual();
            let typing = app.ui.typed > 0;
            let mut dirty: Option<Rect> = None;
            if let Some(ig) = &mut app.iguana {
                if o.moods {
                    ig.sleeping = match o.demo_mood.as_deref() {
                        Some("sleep") => true,
                        Some(_) => false,
                        None => !app.ui.busy && app.last_input.elapsed() > Duration::from_secs(o.sleep_after.max(5) as u64),
                    };
                    if o.demo_mood.as_deref() == Some("angry") && !ig.is_angry() {
                        ig.anger();
                    }
                }
                ig.step(dt, typing, Some(pill));
                let (bx, by, bw, bh) = ig.bbox();
                let now = Rect { x: bx, y: by, w: bw, h: bh };
                let r = last_bbox.map(|l| l.union(now)).unwrap_or(now);
                last_bbox = Some(now);
                dirty = Some(r);
            }
            // linha do tempo (F = duração): entrada = janela se dissolve em F, interface surge de 0,5F a 1,3F;
            // saída = interface some em 0,5F, janela se dissolve de 0,3F a 1,3F. Curva ease-in-out (gradual nas duas pontas).
            let ease = |x: f64| crate::motion::eval(Some([0.4, 0.0, 0.2, 1.0]), x.clamp(0.0, 1.0) as f32) as f64;
            let f = o.fade_ms.max(1.0);
            let (win_a, alpha) = match closing {
                Some(t) => {
                    let t = t.elapsed().as_secs_f64() * 1000.0;
                    if t > 1.3 * f {
                        break Ok(());
                    }
                    (1.0 - ease((t - 0.3 * f) / f), 1.0 - ease(t / (0.5 * f)))
                }
                None if o.fade_ms > 0.0 => {
                    let t = fade_t0.elapsed().as_secs_f64() * 1000.0;
                    let delay = if o.kill_pid.is_none() && !o.demo { 0.5 * f } else { 0.0 };
                    (ease(t / f), ease((t - delay) / (0.8 * f)))
                }
                None => (1.0, 1.0),
            };
            if o.fade_ms > 0.0 && (win_a - last_win_a).abs() > 0.002 {
                last_win_a = win_a;
                app.set_opacity(win_a);
            }
            let want_ui = ui_dirty || anim;
            if alpha < 0.999 || closing.is_some() || (o.fade_ms > 0.0 && win_a < 0.999) {
                app.paint(app.full(), true, alpha)?;
            } else if full_redraw {
                app.paint(app.full(), true, 1.0)?;
            } else if want_ui {
                // a interface fica por cima do mascote: repinta o monitor principal inteiro
                let pr = app.primary_rect();
                let d = dirty.map(|d| d.union(pr)).unwrap_or(pr);
                app.paint(d, true, 1.0)?;
            } else if let Some(d) = dirty {
                // só o mascote mexeu; a interface (que o cobre) só é redesenhada onde há sobreposição
                let pr = app.primary_rect();
                let g = geo(pr.w, pr.h, o.time_size, o.date, o.clock);
                let ui_zone = Rect { x: pr.x + g.cx - 520.0 * g.sc, y: pr.y, w: 1040.0 * g.sc, h: pr.h };
                app.paint(d, d.clip(ui_zone).is_some(), 1.0)?;
            }
            ui_dirty = false;
            if let Some(pid) = reap {
                // recolhe a cobertura (i3lock) já encerrada, para não deixar processo zumbi
                if unsafe { libc::waitpid(pid as i32, std::ptr::null_mut(), libc::WNOHANG) } != 0 {
                    reap = None;
                }
            }
            if !o.demo && o.screen_off > 0 && !app.screen_off && app.last_input.elapsed().as_secs() > o.screen_off as u64 {
                app.screen_off = true;
                let _ = Command::new("xset").args(["dpms", "force", "off"]).stderr(Stdio::null()).spawn();
            }
        }
        if let Some(b) = backdrop {
            if last_geo.elapsed() > Duration::from_millis(200) {
                last_geo = Instant::now();
                if let Some(g) = app.conn.get_geometry(root).ok().and_then(|c| c.reply().ok()) {
                    app.conn.configure_window(b, &ConfigureWindowAux::new().width(g.width as u32).height(g.height as u32))?;
                    app.conn.flush()?;
                }
            }
        }
        if !o.demo && last_raise.elapsed() > Duration::from_millis(700) {
            last_raise = Instant::now();
            for m in &app.mons {
                app.conn.configure_window(m.win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
            }
            app.conn.flush()?;
        }
        std::thread::sleep(Duration::from_millis(6));
    };
    // saída limpa
    if !o.demo {
        let _ = app.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
        let _ = app.conn.ungrab_pointer(x11rb::CURRENT_TIME);
        if app.dunst_was == Some(false) {
            dunst_pause(false);
        }
    }
    for m in &app.mons {
        let _ = app.conn.destroy_window(m.win);
    }
    if let Some(b) = backdrop {
        let _ = app.conn.destroy_window(b);
    }
    let _ = app.conn.flush();
    result
}

fn last_input_ms(app: &App) -> u128 {
    app.last_input.elapsed().as_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use xkbcommon::xkb::keysyms as k;

    #[test]
    fn teclas_do_campo_de_senha() {
        assert_eq!(classify(k::KEY_Return, "\r", false), Act::Submit);
        assert_eq!(classify(k::KEY_KP_Enter, "\r", false), Act::Submit);
        assert_eq!(classify(k::KEY_Escape, "\x1b", false), Act::Clear);
        assert_eq!(classify(k::KEY_BackSpace, "\x08", false), Act::Back);
        assert_eq!(classify(k::KEY_u, "\x15", true), Act::Clear);
        assert_eq!(classify(k::KEY_a, "a", false), Act::Text("a".into()));
        assert_eq!(classify(k::KEY_eacute, "é", false), Act::Text("é".into()));
        assert_eq!(classify(k::KEY_Shift_L, "", false), Act::Ignore);
        assert_eq!(classify(k::KEY_Tab, "\t", false), Act::Ignore);
        assert_eq!(classify(k::KEY_c, "c", true), Act::Ignore);
    }

    #[test]
    fn campo_de_senha_conta_caracteres_e_nao_bytes() {
        let mut u = Ui { pw: vec![], typed: 0, busy: false, wrong: 0.0, shake: 0.0, msg: String::new(), tries: 0, cooldown: 0.0, caps: false };
        u.push("a");
        u.push("é");
        u.push("ç");
        assert_eq!(u.typed, 3);
        u.pop();
        assert_eq!(u.typed, 2);
        assert_eq!(String::from_utf8_lossy(&u.pw), "aé");
        u.clear();
        assert_eq!((u.typed, u.pw.len()), (0, 0));
        u.pop(); // apagar no vazio não quebra
        assert_eq!(u.typed, 0);
    }

    #[test]
    fn geometria_do_campo_de_senha_e_estavel() {
        let g = geo(1920.0, 1080.0, 150.0, true, true);
        assert!((g.pill.0 + g.pill.2 / 2.0 - 960.0).abs() < 0.01);
        assert!(g.pill.1 > g.avatar_cy && g.pill.1 + g.pill.3 < g.chips_y);
        let g2 = geo(3840.0, 2160.0, 150.0, true, true);
        assert!((g2.pill.2 / g.pill.2 - 2.0).abs() < 0.01, "escala com a altura");
    }

    #[test]
    fn retangulos_unem_e_recortam() {
        let a = Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let b = Rect { x: 5.0, y: 5.0, w: 10.0, h: 10.0 };
        assert_eq!(a.union(b), Rect { x: 0.0, y: 0.0, w: 15.0, h: 15.0 });
        assert_eq!(a.clip(b), Some(Rect { x: 5.0, y: 5.0, w: 5.0, h: 5.0 }));
        assert_eq!(a.clip(Rect { x: 50.0, y: 50.0, w: 1.0, h: 1.0 }), None);
    }

    #[test]
    fn chip_de_midia() {
        assert_eq!(media_chip("Playing", "Nirvana", "Something in the Way").as_deref(), Some("󰎇\u{1}Nirvana — Something in the Way"));
        assert_eq!(media_chip("Paused", "", "Faixa").as_deref(), Some("󰏤\u{1}Faixa"));
        assert_eq!(media_chip("Stopped", "a", "b"), None);
        assert_eq!(media_chip("Playing", "a", ""), None);
        let longo = media_chip("Playing", &"a".repeat(40), &"b".repeat(40)).unwrap();
        assert!(longo.chars().count() <= 49 && longo.ends_with('…'));
    }

    #[test]
    fn contagem_de_notificacoes() {
        assert_eq!(parse_count("3\n"), 3);
        assert_eq!(parse_count(""), 0);
        assert_eq!(parse_count("erro"), 0);
    }

    #[test]
    fn data_comeca_em_maiuscula() {
        assert!(date_text().chars().next().is_some_and(|c| !c.is_lowercase()));
    }
}
