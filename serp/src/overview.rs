// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Visão geral dos workspaces (estilo GNOME/Hyprland): uma grade com todos os workspaces do monitor, cada um mostrando as janelas
//! nas posições reais, com miniaturas, e arrastar e soltar de janelas entre workspaces.
//!
//! Mouse: clique num workspace para ir até ele · clique numa janela para focá-la · ARRASTE uma janela para outro workspace.
//! Teclado: setas escolhem o workspace · Enter vai · 1…0 vão direto · Esc fecha.
//!
//! Janelas de workspaces escondidos não podem ser capturadas ao vivo (o X as desmapeia), então a troca de workspace (`serp ws`)
//! guarda uma miniatura de cada janela ao SAIR dele (`cache_current`); a visão geral e o Alt+Tab usam essas miniaturas.
use crate::lockui::{Anchor, Rgb, kb_names, rrect, text_at};
use crate::{config::Settings, palette, paths};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::collections::HashMap;
use std::process::Command;
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

const THUMB_W: u32 = 520;

#[derive(Clone, Debug, PartialEq)]
pub struct WinR {
    pub id: u32,
    pub class: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub floating: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desk {
    pub name: String,
    pub focused: bool,
    pub wins: Vec<WinR>,
}

fn bspc(args: &[&str]) -> String {
    Command::new("bspc").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn rect(v: &serde_json::Value) -> Option<(f64, f64, f64, f64)> {
    Some((v["x"].as_f64()?, v["y"].as_f64()?, v["width"].as_f64()?, v["height"].as_f64()?))
}

/// Workspaces do monitor que contém o ponto `(px, py)`, com as janelas nas posições reais (relativas ao monitor).
/// Devolve também o retângulo do monitor.
pub fn parse_desks(state: &serde_json::Value, px: i32, py: i32) -> Option<(Vec<Desk>, (f64, f64, f64, f64))> {
    fn walk(n: &serde_json::Value, ox: f64, oy: f64, out: &mut Vec<WinR>) {
        if n.is_null() {
            return;
        }
        if let Some(c) = n.get("client").filter(|c| !c.is_null()) {
            if !n["hidden"].as_bool().unwrap_or(false) {
                let floating = c["state"].as_str() == Some("floating");
                let r = if floating { rect(&c["floatingRectangle"]) } else { rect(&n["rectangle"]) };
                if let Some((x, y, w, h)) = r {
                    out.push(WinR { id: n["id"].as_u64().unwrap_or(0) as u32, class: c["className"].as_str().unwrap_or("?").to_string(), x: x - ox, y: y - oy, w, h, floating });
                }
            }
        }
        walk(&n["firstChild"], ox, oy, out);
        walk(&n["secondChild"], ox, oy, out);
    }
    let mons = state["monitors"].as_array()?;
    let pick = mons.iter().find(|m| rect(&m["rectangle"]).map(|(x, y, w, h)| (px as f64) >= x && (px as f64) < x + w && (py as f64) >= y && (py as f64) < y + h).unwrap_or(false)).or(mons.first())?;
    let mr = rect(&pick["rectangle"])?;
    let fd = pick["focusedDesktopId"].as_u64();
    let mut desks = vec![];
    for d in pick["desktops"].as_array()? {
        let mut wins = vec![];
        walk(&d["root"], mr.0, mr.1, &mut wins);
        desks.push(Desk { name: d["name"].as_str().unwrap_or("?").to_string(), focused: d["id"].as_u64() == fd, wins });
    }
    Some((desks, mr))
}

// ───────────────────────── miniaturas ─────────────────────────
fn thumb_dir() -> std::path::PathBuf {
    paths::cache_dir().join("ws-thumbs")
}

pub fn thumb_path(id: u32) -> std::path::PathBuf {
    thumb_dir().join(format!("{id}.png"))
}

/// Superfície do cairo (BGRX) -> miniatura PNG de até THUMB_W de largura.
fn save_thumb(id: u32, surf: &mut ImageSurface) {
    surf.flush();
    let (w, h, stride) = (surf.width() as u32, surf.height() as u32, surf.stride() as usize);
    let Ok(data) = surf.data() else { return };
    let mut img = image::RgbaImage::new(w, h);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let o = y * stride + x * 4;
            img.put_pixel(x as u32, y as u32, image::Rgba([data[o + 2], data[o + 1], data[o], 255]));
        }
    }
    drop(data);
    let nw = THUMB_W.min(w);
    let nh = ((h as f64) * nw as f64 / w as f64).max(1.0) as u32;
    let small = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
    let _ = std::fs::create_dir_all(thumb_dir());
    let _ = small.save(thumb_path(id));
}

pub fn load_thumb(id: u32) -> Option<ImageSurface> {
    let img = image::open(thumb_path(id)).ok()?.to_rgba8();
    crate::clippick::bgra(&img)
}

/// Guarda a miniatura das janelas visíveis do workspace atual. Chamado por `serp ws` ANTES de trocar de workspace.
pub fn cache_current() {
    let ids: Vec<u32> = bspc(&["query", "-N", "-d", "focused", "-n", ".window.!hidden"]).lines().filter_map(|l| u32::from_str_radix(l.trim().trim_start_matches("0x"), 16).ok()).take(10).collect();
    if ids.is_empty() {
        return;
    }
    let Ok((conn, _)) = RustConnection::connect(None) else { return };
    for id in ids {
        if let Some(mut s) = crate::switcher::snapshot(&conn, id) {
            save_thumb(id, &mut s);
        }
    }
    // apaga as de janelas que não existem mais
    let live: Vec<String> = bspc(&["query", "-N", "-n", ".window"]).lines().filter_map(|l| u32::from_str_radix(l.trim().trim_start_matches("0x"), 16).ok()).map(|i| format!("{i}.png")).collect();
    if let Ok(rd) = std::fs::read_dir(thumb_dir()) {
        for e in rd.flatten() {
            if !live.contains(&e.file_name().to_string_lossy().to_string()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

// ───────────────────────── janela ─────────────────────────
struct Pal {
    bg: Rgb,
    surface: Rgb,
    surface_hi: Rgb,
    text: Rgb,
    subtext: Rgb,
    primary: Rgb,
    on_primary: Rgb,
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// altura da área de janelas (sem o rótulo)
    ah: f64,
}

/// Grade de células: colunas, linhas e o tamanho de cada uma, mantendo a proporção do monitor.
pub fn grid(n: usize, cols: usize, sw: f64, sh: f64, mon_w: f64, mon_h: f64) -> Vec<(f64, f64, f64, f64)> {
    let cols = cols.clamp(1, n.max(1));
    let rows = n.div_ceil(cols).max(1);
    let (margin, gap, label) = (48.0, 22.0, 30.0);
    let mut cw = (sw - 2.0 * margin - (cols as f64 - 1.0) * gap) / cols as f64;
    let mut ch = cw * mon_h / mon_w;
    // se não couber na altura, encolhe pela altura
    let max_ch = (sh - 2.0 * margin - (rows as f64 - 1.0) * gap) / rows as f64 - label;
    if ch > max_ch {
        ch = max_ch;
        cw = ch * mon_w / mon_h;
    }
    let total_w = cols as f64 * cw + (cols as f64 - 1.0) * gap;
    let total_h = rows as f64 * (ch + label) + (rows as f64 - 1.0) * gap;
    let (x0, y0) = ((sw - total_w) / 2.0, (sh - total_h) / 2.0);
    (0..n).map(|i| (x0 + (i % cols) as f64 * (cw + gap), y0 + (i / cols) as f64 * (ch + label + gap), cw, ch)).collect()
}

struct App {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    sw: f64,
    sh: f64,
    mon: (f64, f64, f64, f64),
    desks: Vec<Desk>,
    cells: Vec<Cell>,
    thumbs: HashMap<u32, ImageSurface>,
    pal: Pal,
    font: String,
    frame: ImageSurface,
    sel: usize,
    hover_win: Option<u32>,
    /// (janela, workspace de origem, onde começou, se já virou arrasto)
    drag: Option<(u32, usize, (f64, f64), bool)>,
    ptr: (f64, f64),
    xstate: xkb::State,
    go: Option<String>,
    focus_win: Option<u32>,
    quit: bool,
    dirty: bool,
}

impl App {
    fn win_rect(&self, ci: usize, w: &WinR) -> (f64, f64, f64, f64) {
        let c = self.cells[ci];
        let k = c.w / self.mon.2;
        (c.x + w.x * k + 1.5, c.y + w.y * k + 1.5, (w.w * k - 3.0).max(6.0), (w.h * k - 3.0).max(6.0))
    }

    fn cell_at(&self, x: f64, y: f64) -> Option<usize> {
        self.cells.iter().position(|c| x >= c.x - 6.0 && x <= c.x + c.w + 6.0 && y >= c.y - 6.0 && y <= c.y + c.ah + 30.0)
    }

    fn win_at(&self, x: f64, y: f64) -> Option<(usize, u32)> {
        let ci = self.cell_at(x, y)?;
        // a mais de cima: percorre ao contrário (flutuantes por último = por cima)
        self.desks[ci].wins.iter().rev().find(|w| {
            let (rx, ry, rw, rh) = self.win_rect(ci, w);
            x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
        }).map(|w| (ci, w.id))
    }

    fn reload(&mut self) {
        let state: serde_json::Value = serde_json::from_str(&bspc(&["wm", "-d"])).unwrap_or_default();
        if let Some((d, _)) = parse_desks(&state, (self.mon.0 + 1.0) as i32, (self.mon.1 + 1.0) as i32) {
            self.desks = d;
        }
        self.dirty = true;
    }

    fn key(&mut self, kc: u32) {
        use xkbcommon::xkb::keysyms as k;
        let code = xkb::Keycode::new(kc);
        let sym = self.xstate.key_get_one_sym(code).raw();
        let utf8 = self.xstate.key_get_utf8(code);
        self.xstate.update_key(code, xkb::KeyDirection::Down);
        let n = self.desks.len();
        let cols = self.cols();
        match sym {
            k::KEY_Escape => self.quit = true,
            k::KEY_Left => self.sel = self.sel.saturating_sub(1),
            k::KEY_Right => self.sel = (self.sel + 1).min(n - 1),
            k::KEY_Up => self.sel = self.sel.saturating_sub(cols),
            k::KEY_Down => self.sel = (self.sel + cols).min(n - 1),
            k::KEY_Return | k::KEY_KP_Enter => {
                self.go = Some(self.desks[self.sel].name.clone());
                self.quit = true;
            }
            _ => {
                if let Some(d) = utf8.chars().next().filter(|c| c.is_ascii_digit()) {
                    let name = if d == '0' { "10".to_string() } else { d.to_string() };
                    if self.desks.iter().any(|x| x.name == name) {
                        self.go = Some(name);
                        self.quit = true;
                    }
                }
            }
        }
        self.dirty = true;
    }

    fn cols(&self) -> usize {
        if self.cells.len() < 2 {
            return 1;
        }
        self.cells.iter().take_while(|c| (c.y - self.cells[0].y).abs() < 1.0).count().max(1)
    }

    fn draw(&mut self) {
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        col(p.bg);
        let _ = cr.paint();
        for (ci, d) in self.desks.iter().enumerate() {
            let c = self.cells[ci];
            let is_sel = ci == self.sel;
            let is_drop = self.drag.as_ref().is_some_and(|(_, from, _, moving)| *moving && *from != ci && self.cell_at(self.ptr.0, self.ptr.1) == Some(ci));
            rrect(&cr, c.x - 4.0, c.y - 4.0, c.w + 8.0, c.ah + 8.0, 14.0);
            col(if is_drop { p.surface_hi } else { p.surface });
            let _ = cr.fill_preserve();
            if is_sel || is_drop || d.focused {
                col(if is_drop || is_sel { p.primary } else { p.subtext });
                cr.set_line_width(if is_drop || is_sel { 3.0 } else { 1.5 });
                let _ = cr.stroke();
            } else {
                cr.new_path();
            }
            // janelas
            for w in &d.wins {
                if self.drag.as_ref().is_some_and(|(id, _, _, moving)| *moving && *id == w.id) {
                    continue; // a que está sendo arrastada aparece só no cursor
                }
                let (rx, ry, rw, rh) = self.win_rect(ci, w);
                rrect(&cr, rx, ry, rw, rh, 5.0);
                col(p.surface_hi);
                let _ = cr.fill_preserve();
                if let Some(img) = self.thumbs.get(&w.id) {
                    cr.save().ok();
                    cr.clip_preserve();
                    cr.translate(rx, ry);
                    cr.scale(rw / img.width().max(1) as f64, rh / img.height().max(1) as f64);
                    let _ = cr.set_source_surface(img, 0.0, 0.0);
                    let _ = cr.paint();
                    cr.restore().ok();
                } else {
                    cr.new_path();
                    let initial: String = w.class.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                    text_at(&cr, &initial, &font, rx + rw / 2.0, ry + rh / 2.0 - (rh.min(rw) * 0.25).min(26.0), (rh.min(rw) * 0.5).clamp(12.0, 52.0), p.subtext, 1.0, true, Anchor::Center, false);
                }
                rrect(&cr, rx, ry, rw, rh, 5.0);
                col(if self.hover_win == Some(w.id) { p.primary } else { p.surface });
                cr.set_line_width(if self.hover_win == Some(w.id) { 2.5 } else { 1.0 });
                let _ = cr.stroke();
            }
            // rótulo do workspace
            text_at(&cr, &d.name, &font, c.x + c.w / 2.0, c.y + c.ah + 10.0, 14.0, if is_sel || d.focused { p.text } else { p.subtext }, 1.0, is_sel || d.focused, Anchor::Center, false);
            if d.wins.is_empty() {
                text_at(&cr, "vazio", &font, c.x + c.w / 2.0, c.y + c.ah / 2.0 - 8.0, 13.0, p.subtext, 0.5, false, Anchor::Center, false);
            }
        }
        // janela em arrasto, ao redor do cursor
        if let Some((id, from, _, true)) = self.drag {
            if let Some(w) = self.desks[from].wins.iter().find(|w| w.id == id) {
                let k = self.cells[from].w / self.mon.2;
                let (gw, gh) = ((w.w * k * 1.15).max(60.0), (w.h * k * 1.15).max(40.0));
                let (gx, gy) = (self.ptr.0 - gw / 2.0, self.ptr.1 - gh / 2.0);
                rrect(&cr, gx, gy, gw, gh, 6.0);
                col(p.surface_hi);
                let _ = cr.fill_preserve();
                if let Some(img) = self.thumbs.get(&id) {
                    cr.save().ok();
                    cr.clip_preserve();
                    cr.translate(gx, gy);
                    cr.scale(gw / img.width().max(1) as f64, gh / img.height().max(1) as f64);
                    let _ = cr.set_source_surface(img, 0.0, 0.0);
                    cr.paint_with_alpha(0.9).ok();
                    cr.restore().ok();
                }
                rrect(&cr, gx, gy, gw, gh, 6.0);
                col(p.primary);
                cr.set_line_width(2.5);
                let _ = cr.stroke();
            }
        }
        text_at(&cr, "arraste uma janela para outro workspace · clique para ir · Esc fecha", &font, self.sw / 2.0, self.sh - 30.0, 12.0, p.subtext, 0.8, false, Anchor::Center, false);
    }

    fn present(&mut self) -> Result<()> {
        self.frame.flush();
        let stride = self.frame.stride() as usize;
        let data = self.frame.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
        let row = self.sw as usize * 4;
        let per = (self.conn.maximum_request_bytes().saturating_sub(64) / row).max(1);
        let depth = self.conn.setup().roots[0].root_depth;
        let mut y = 0usize;
        while y < self.sh as usize {
            let n = per.min(self.sh as usize - y);
            let mut buf = Vec::with_capacity(n * row);
            for k in 0..n {
                buf.extend_from_slice(&data[(y + k) * stride..(y + k) * stride + row]);
            }
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.win, self.gc, self.sw as u16, n as u16, 0, y as i16, 0, depth, &buf)?;
            y += n;
        }
        self.conn.flush()?;
        self.dirty = false;
        Ok(())
    }
}

fn pid_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-overview.pid")
}

/// Abre a visão geral; se já estiver aberta, fecha (a mesma tecla abre e fecha).
pub fn run() -> Result<()> {
    let s = Settings::load()?;
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if pid != std::process::id() as i32
            && std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false)
            && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("overview")).unwrap_or(false)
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
    let (go, focus) = r?;
    if let Some(id) = focus {
        crate::switcher::focus(id);
    } else if let Some(name) = go {
        // pela troca animada do serp (deslize), com o bspc como plano B
        let st = Command::new("/proc/self/exe").args(["ws", "goto", &name]).status();
        if !st.map(|s| s.success()).unwrap_or(false) {
            bspc(&["desktop", "-f", &name]);
        }
    }
    Ok(())
}

fn run_inner(s: &Settings) -> Result<(Option<String>, Option<u32>)> {
    let state: serde_json::Value = serde_json::from_str(&bspc(&["wm", "-d"])).context("não consegui ler o estado do bspwm")?;
    let (conn, sn) = RustConnection::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let ptr = conn.query_pointer(root)?.reply()?;
    let (mut mx, mut my, mut mw, mut mh) = (0i32, 0i32, screen.width_in_pixels as i32, screen.height_in_pixels as i32);
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            if let Some(m) = r.monitors.iter().find(|m| (ptr.root_x as i32) >= m.x as i32 && (ptr.root_x as i32) < m.x as i32 + m.width as i32 && (ptr.root_y as i32) >= m.y as i32 && (ptr.root_y as i32) < m.y as i32 + m.height as i32).or(r.monitors.first()) {
                (mx, my, mw, mh) = (m.x as i32, m.y as i32, m.width as i32, m.height as i32);
            }
        }
    }
    let (desks, mon) = parse_desks(&state, ptr.root_x as i32, ptr.root_y as i32).context("não achei os workspaces deste monitor")?;
    if desks.is_empty() {
        bail!("nenhum workspace");
    }
    // miniaturas: ao vivo nos workspaces visíveis (e já guardadas), do cache nos escondidos
    let mut thumbs: HashMap<u32, ImageSurface> = HashMap::new();
    for d in &desks {
        for w in &d.wins {
            let live = if d.focused { crate::switcher::snapshot(&conn, w.id) } else { None };
            match live {
                Some(mut sfc) => {
                    save_thumb(w.id, &mut sfc);
                    thumbs.insert(w.id, sfc);
                }
                None => {
                    if let Some(t) = load_thumb(w.id) {
                        thumbs.insert(w.id, t);
                    }
                }
            }
        }
    }
    let (sw, sh) = (mw as f64, mh as f64);
    let cols = s.overview.columns.clamp(1, 10) as usize;
    let cells: Vec<Cell> = grid(desks.len(), cols, sw, sh, mon.2, mon.3).into_iter().map(|(x, y, w, h)| Cell { x, y, w, h, ah: h }).collect();
    let (pm, _) = palette::resolve(s)?;
    let pal = Pal {
        bg: rgb(&pm, "bg", "#181825"),
        surface: rgb(&pm, "surface", "#313244"),
        surface_hi: rgb(&pm, "surface_hi", "#45475a"),
        text: rgb(&pm, "text", "#cdd6f4"),
        subtext: rgb(&pm, "subtext", "#a6adc8"),
        primary: rgb(&pm, "primary", "#cba6f7"),
        on_primary: rgb(&pm, "on_primary", "#181825"),
    };
    let _ = pal.on_primary;
    let win = conn.generate_id()?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        root,
        mx as i16,
        my as i16,
        mw as u16,
        mh as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
    )?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-overview\0SerpOverview\0")?;
    // um pouco translúcida (o picom aplica)
    if let Ok(a) = conn.intern_atom(false, b"_NET_WM_WINDOW_OPACITY")?.reply() {
        conn.change_property32(PropMode::REPLACE, win, a.atom, AtomEnum::CARDINAL, &[(0.97f64 * u32::MAX as f64) as u32])?;
    }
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
    let sel = desks.iter().position(|d| d.focused).unwrap_or(0);
    let mut app = App {
        conn,
        win,
        gc,
        sw,
        sh,
        mon,
        desks,
        cells,
        thumbs,
        pal,
        font: s.fonts.ui.clone(),
        frame: ImageSurface::create(Format::Rgb24, mw, mh)?,
        sel,
        hover_win: None,
        drag: None,
        ptr: (ptr.root_x as f64 - mx as f64, ptr.root_y as f64 - my as f64),
        xstate,
        go: None,
        focus_win: None,
        quit: false,
        dirty: true,
    };
    let mut moved = Instant::now();
    while !app.quit {
        while let Some(ev) = app.conn.poll_for_event()? {
            match ev {
                Event::KeyPress(e) => app.key(e.detail as u32),
                Event::KeyRelease(e) => {
                    app.xstate.update_key(xkb::Keycode::new(e.detail as u32), xkb::KeyDirection::Up);
                }
                Event::ButtonPress(e) if e.detail == 1 => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if let Some((ci, id)) = app.win_at(x, y) {
                        app.drag = Some((id, ci, (x, y), false));
                    } else if let Some(ci) = app.cell_at(x, y) {
                        app.go = Some(app.desks[ci].name.clone());
                        app.quit = true;
                    } else {
                        app.quit = true; // clicou no fundo
                    }
                }
                Event::ButtonRelease(e) if e.detail == 1 => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if let Some((id, from, _, moving)) = app.drag.take() {
                        if moving {
                            if let Some(to) = app.cell_at(x, y).filter(|t| *t != from) {
                                // solta num workspace diferente: move a janela (sem seguir) e atualiza a tela
                                let node = format!("0x{id:08X}");
                                bspc(&["node", &node, "-d", &app.desks[to].name]);
                                std::thread::sleep(Duration::from_millis(120));
                                app.reload();
                            }
                        } else {
                            app.focus_win = Some(id);
                            app.quit = true;
                        }
                    }
                    app.dirty = true;
                }
                Event::MotionNotify(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    app.ptr = (x, y);
                    if let Some((id, from, (sx, sy), moving)) = app.drag {
                        if !moving && ((x - sx).powi(2) + (y - sy).powi(2)).sqrt() > 8.0 {
                            app.drag = Some((id, from, (sx, sy), true));
                        }
                        app.dirty = true;
                    } else if moved.elapsed() > Duration::from_millis(16) {
                        moved = Instant::now();
                        let hw = app.win_at(x, y).map(|(_, id)| id);
                        let hc = app.cell_at(x, y);
                        if hw != app.hover_win || hc.is_some_and(|c| c != app.sel) {
                            app.hover_win = hw;
                            if let Some(c) = hc {
                                app.sel = c;
                            }
                            app.dirty = true;
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        if app.dirty {
            app.draw();
            app.present()?;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    let _ = app.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
    let _ = app.conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let _ = app.conn.destroy_window(app.win);
    let _ = app.conn.flush();
    Ok((app.go.take(), app.focus_win.take()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> serde_json::Value {
        serde_json::json!({
            "monitors": [
              { "rectangle": {"x":0,"y":0,"width":1920,"height":1080}, "focusedDesktopId": 2, "desktops": [
                { "id": 1, "name": "1", "root": { "id": 11, "hidden": false, "rectangle": {"x":0,"y":0,"width":960,"height":1080}, "client": {"className":"Alacritty","state":"tiled"}, "firstChild": null, "secondChild": null } },
                { "id": 2, "name": "2", "root": { "id": 0, "firstChild": { "id": 21, "hidden": false, "rectangle": {"x":0,"y":0,"width":960,"height":1080}, "client": {"className":"Brave","state":"tiled"}, "firstChild": null, "secondChild": null },
                  "secondChild": { "id": 22, "hidden": false, "rectangle": {"x":960,"y":0,"width":960,"height":1080}, "client": {"className":"mpv","state":"floating","floatingRectangle":{"x":300,"y":200,"width":640,"height":360}}, "firstChild": null, "secondChild": null } } },
                { "id": 3, "name": "3", "root": null }
              ] },
              { "rectangle": {"x":1920,"y":0,"width":1366,"height":768}, "focusedDesktopId": 9, "desktops": [
                { "id": 9, "name": "9", "root": { "id": 91, "hidden": true, "rectangle": {"x":1920,"y":0,"width":1366,"height":768}, "client": {"className":"x","state":"tiled"}, "firstChild": null, "secondChild": null } }
              ] }
            ]
        })
    }

    #[test]
    fn workspaces_do_monitor_certo_com_geometria_relativa() {
        let (d, mon) = parse_desks(&sample(), 100, 100).unwrap();
        assert_eq!(mon, (0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(d.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["1", "2", "3"]);
        assert!(d[1].focused && !d[0].focused);
        assert_eq!(d[0].wins.len(), 1);
        assert_eq!(d[1].wins.len(), 2);
        assert!(d[2].wins.is_empty(), "workspace vazio");
        let f = d[1].wins.iter().find(|w| w.class == "mpv").unwrap();
        assert!(f.floating && (f.x, f.y, f.w, f.h) == (300.0, 200.0, 640.0, 360.0));
        // o segundo monitor: coordenadas relativas ao próprio monitor e janelas escondidas ignoradas
        let (d2, mon2) = parse_desks(&sample(), 2500, 100).unwrap();
        assert_eq!(mon2.0, 1920.0);
        assert_eq!(d2.len(), 1);
        assert!(d2[0].wins.is_empty(), "a janela hidden não aparece");
    }

    #[test]
    fn grade_cabe_na_tela_sem_sobrepor() {
        for (n, cols) in [(10, 5), (10, 4), (4, 4), (1, 1), (7, 3)] {
            let g = grid(n, cols, 1920.0, 1080.0, 1920.0, 1080.0);
            assert_eq!(g.len(), n);
            for (x, y, w, h) in &g {
                assert!(*x >= 0.0 && *y >= 0.0 && x + w <= 1920.0 && y + h <= 1080.0, "{n}/{cols}: {x},{y},{w},{h}");
                assert!((w / h - 1920.0 / 1080.0).abs() < 0.01, "mantém a proporção do monitor");
            }
            for i in 0..n {
                for j in i + 1..n {
                    let (a, b) = (g[i], g[j]);
                    assert!(a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1, "células {i} e {j} se sobrepõem");
                }
            }
        }
        // monitor menor e mais quadrado
        let g = grid(10, 5, 1366.0, 768.0, 1366.0, 768.0);
        assert!(g.iter().all(|(x, y, w, h)| x + w <= 1366.0 && y + h <= 768.0));
    }
}
