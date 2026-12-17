// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Visão geral do tmux (Super+Alt+Tab): todas as sessões e janelas do tmux, cada janela com uma prévia do TEXTO do painel ativo,
//! no mesmo estilo da visão geral dos workspaces (Super+Ctrl+Tab).
//!
//! Mouse: clique numa janela para ir até ela (o terminal da sessão é trazido à frente; se a sessão não tiver terminal, abre um) ·
//! ARRASTE uma janela para outra sessão para movê-la · roda do mouse rola.
//! Teclado: `h j k l`/setas escolhem · `Enter` vai · `n` nova janela na sessão · `N` nova sessão · `x` (duas vezes) fecha a janela ·
//! `X` (duas vezes) fecha a sessão · `Esc`/`q` fecha.
//!
//! O terminal de cada sessão é achado pelo título "[sessão] janela" (opção `tmux.titles`): funciona em qualquer terminal.
use crate::lockui::{Anchor, Rgb, kb_names, layout, rrect, text_at};
use crate::{config::Settings, palette};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

const CARD_W: f64 = 270.0;
const CARD_H: f64 = 168.0;
const GAP: f64 = 16.0;
const HEAD_H: f64 = 38.0;
const MARGIN: f64 = 48.0;
const PREVIEW_LINES: usize = 9;
const PREVIEW_COLS: usize = 38;

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub idx: u32,
    pub name: String,
    pub active: bool,
    pub panes: u32,
    pub cmd: String,
    pub preview: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sess {
    pub name: String,
    pub attached: u32,
    pub wins: Vec<Win>,
}

fn tmux(args: &[&str]) -> String {
    Command::new("tmux").args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

/// Últimas linhas úteis do texto de um painel, cortadas na largura da prévia.
pub fn preview_lines(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end()).collect();
    let last = lines.iter().rposition(|l| !l.is_empty()).map(|i| i + 1).unwrap_or(0);
    let start = last.saturating_sub(PREVIEW_LINES);
    lines[start..last].iter().map(|l| l.chars().take(PREVIEW_COLS).collect()).collect()
}

/// `list-sessions` + `list-windows -a` (campos separados por tab) -> sessões com janelas (sem as prévias).
pub fn parse(sessions: &str, windows: &str) -> Vec<Sess> {
    let mut v: Vec<Sess> = sessions
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Sess { name: f.next()?.to_string(), attached: f.next()?.parse().unwrap_or(0), wins: vec![] })
        })
        .collect();
    for l in windows.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 6 {
            continue;
        }
        if let Some(s) = v.iter_mut().find(|s| s.name == f[0]) {
            s.wins.push(Win { idx: f[1].parse().unwrap_or(0), name: f[2].into(), active: f[3] == "1", panes: f[4].parse().unwrap_or(1), cmd: f[5].into(), preview: vec![] });
        }
    }
    v
}

pub fn load() -> Vec<Sess> {
    let mut v = parse(&tmux(&["list-sessions", "-F", "#{session_name}\t#{session_attached}"]), &tmux(&["list-windows", "-a", "-F", "#{session_name}\t#{window_index}\t#{window_name}\t#{window_active}\t#{window_panes}\t#{pane_current_command}"]));
    for s in &mut v {
        for w in &mut s.wins {
            w.preview = preview_lines(&tmux(&["capture-pane", "-p", "-t", &format!("{}:{}", s.name, w.idx)]));
        }
    }
    v
}

/// Janelas X cujo título começa com "[sessão]" (o `set-titles-string` do tema gerado).
fn terminals_of(session: &str) -> Vec<u32> {
    let pat = format!("^\\[{}\\]", session.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_', "."));
    Command::new("xdotool").args(["search", "--name", &pat]).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.trim().parse().ok()).collect()).unwrap_or_default()
}

/// Seleciona a janela no tmux e traz o terminal da sessão à frente (ou abre um terminal ligado à sessão).
fn go(s: &Settings, sess: &str, idx: u32) {
    let target = format!("{sess}:{idx}");
    let _ = Command::new("tmux").args(["select-window", "-t", &target]).status();
    match terminals_of(sess).first() {
        Some(&id) => crate::switcher::focus(id),
        None => {
            let term = if s.terminal.command.is_empty() { "ghostty".to_string() } else { s.terminal.command.clone() };
            let _ = Command::new(term).args(["-e", "tmux", "attach-session", "-t", sess]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        }
    }
}

struct Pal {
    bg: Rgb,
    surface: Rgb,
    surface_hi: Rgb,
    text: Rgb,
    subtext: Rgb,
    primary: Rgb,
    on_primary: Rgb,
    error: Rgb,
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Header(usize),
    Card(usize, usize),
    NewWin(usize),
}

#[derive(Clone, Copy, Debug)]
struct Item {
    kind: Kind,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Posições (sem rolagem) de cabeçalhos, cartões e botões "+" para as sessões dadas, numa tela de largura `sw`. Devolve também a altura total.
pub fn flow(counts: &[usize], sw: f64) -> (Vec<(usize, Option<usize>, f64, f64, f64, f64)>, f64) {
    // (sessão, janela (None = cabeçalho; Some(n) com n == contagem = botão "+"), x, y, w, h)
    let per_row = (((sw - 2.0 * MARGIN + GAP) / (CARD_W + GAP)).floor() as usize).max(1);
    let mut out = vec![];
    let mut y = MARGIN;
    for (si, &n) in counts.iter().enumerate() {
        out.push((si, None, MARGIN, y, sw - 2.0 * MARGIN, HEAD_H));
        y += HEAD_H + 8.0;
        let total = n + 1; // + o botão de nova janela
        for k in 0..total {
            let (r, c) = (k / per_row, k % per_row);
            out.push((si, Some(k), MARGIN + c as f64 * (CARD_W + GAP), y + r as f64 * (CARD_H + GAP), CARD_W, CARD_H));
        }
        y += total.div_ceil(per_row) as f64 * (CARD_H + GAP) + 14.0;
    }
    (out, y + MARGIN)
}

struct App {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    sw: f64,
    sh: f64,
    pal: Pal,
    font: String,
    frame: ImageSurface,
    s: Settings,
    data: Vec<Sess>,
    sel: (usize, usize),
    scroll: f64,
    hover: Option<Kind>,
    /// (sessão, janela, ponto de partida, já virou arrasto)
    drag: Option<(usize, usize, (f64, f64), bool)>,
    ptr: (f64, f64),
    /// ação destrutiva armada (esperando a confirmação)
    armed: Option<(Kind, Instant)>,
    msg: Option<(String, Instant)>,
    xstate: xkb::State,
    go_to: Option<(String, u32)>,
    quit: bool,
    dirty: bool,
}

impl App {
    fn items(&self) -> Vec<Item> {
        let counts: Vec<usize> = self.data.iter().map(|s| s.wins.len()).collect();
        let (raw, _) = flow(&counts, self.sw);
        raw.into_iter()
            .map(|(si, k, x, y, w, h)| Item {
                kind: match k {
                    None => Kind::Header(si),
                    Some(n) if n >= self.data[si].wins.len() => Kind::NewWin(si),
                    Some(n) => Kind::Card(si, n),
                },
                x,
                y: y - self.scroll,
                w,
                h,
            })
            .collect()
    }

    fn total_h(&self) -> f64 {
        flow(&self.data.iter().map(|s| s.wins.len()).collect::<Vec<_>>(), self.sw).1
    }

    fn at(&self, x: f64, y: f64) -> Option<Kind> {
        self.items().iter().find(|it| x >= it.x && x <= it.x + it.w && y >= it.y && y <= it.y + it.h).map(|it| it.kind)
    }

    /// Sessão sob o ponto (cabeçalho, cartões ou o espaço entre eles): alvo do "soltar".
    fn session_at(&self, x: f64, y: f64) -> Option<usize> {
        let its = self.items();
        let mut best: Option<(usize, f64)> = None;
        for it in &its {
            let si = match it.kind {
                Kind::Header(s) | Kind::Card(s, _) | Kind::NewWin(s) => s,
            };
            let (top, bottom) = its.iter().filter(|o| matches!(o.kind, Kind::Header(s) | Kind::Card(s, _) | Kind::NewWin(s) if s == si)).fold((f64::MAX, f64::MIN), |a, o| (a.0.min(o.y), a.1.max(o.y + o.h)));
            if y >= top - 6.0 && y <= bottom + 8.0 && x >= MARGIN - 8.0 {
                best = Some((si, top));
            }
        }
        best.map(|b| b.0)
    }

    fn reload(&mut self) {
        self.data = load();
        if self.data.is_empty() {
            self.quit = true;
        }
        self.sel.0 = self.sel.0.min(self.data.len().saturating_sub(1));
        self.sel.1 = self.sel.1.min(self.data.get(self.sel.0).map(|s| s.wins.len().saturating_sub(1)).unwrap_or(0));
        self.dirty = true;
    }

    fn say(&mut self, m: impl Into<String>) {
        self.msg = Some((m.into(), Instant::now()));
        self.dirty = true;
    }

    fn activate(&mut self, k: Kind) {
        match k {
            Kind::Card(si, wi) => {
                self.go_to = Some((self.data[si].name.clone(), self.data[si].wins[wi].idx));
                self.quit = true;
            }
            Kind::NewWin(si) => {
                let name = self.data[si].name.clone();
                let _ = Command::new("tmux").args(["new-window", "-d", "-t", &format!("{name}:")]).status();
                self.reload();
            }
            Kind::Header(_) => {}
        }
    }

    /// Ação destrutiva com confirmação: o primeiro toque arma (5 s), o segundo executa.
    fn destroy(&mut self, k: Kind) {
        let armed = self.armed.is_some_and(|(a, t)| a == k && t.elapsed() < Duration::from_secs(5));
        if !armed {
            self.armed = Some((k, Instant::now()));
            self.say("aperte de novo para confirmar (ou Esc)");
            return;
        }
        self.armed = None;
        match k {
            Kind::Card(si, wi) => {
                let t = format!("{}:{}", self.data[si].name, self.data[si].wins[wi].idx);
                let _ = Command::new("tmux").args(["kill-window", "-t", &t]).status();
            }
            Kind::Header(si) => {
                let _ = Command::new("tmux").args(["kill-session", "-t", &self.data[si].name]).status();
            }
            Kind::NewWin(_) => {}
        }
        self.reload();
    }

    fn move_sel(&mut self, dsi: i32, dwi: i32) {
        let n = self.data.len() as i32;
        if n == 0 {
            return;
        }
        if dsi != 0 {
            self.sel.0 = (self.sel.0 as i32 + dsi).clamp(0, n - 1) as usize;
            self.sel.1 = self.sel.1.min(self.data[self.sel.0].wins.len().saturating_sub(1));
        }
        if dwi != 0 {
            let m = self.data[self.sel.0].wins.len() as i32;
            self.sel.1 = (self.sel.1 as i32 + dwi).clamp(0, (m - 1).max(0)) as usize;
        }
        self.armed = None;
        // mantém a seleção visível
        if let Some(it) = self.items().iter().find(|i| i.kind == Kind::Card(self.sel.0, self.sel.1)).copied() {
            if it.y < 20.0 {
                self.scroll = (self.scroll + it.y - 20.0).max(0.0);
            } else if it.y + it.h > self.sh - 40.0 {
                self.scroll += it.y + it.h - (self.sh - 40.0);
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
        let cur = if self.data.get(self.sel.0).is_some_and(|s| !s.wins.is_empty()) { Kind::Card(self.sel.0, self.sel.1) } else { Kind::Header(self.sel.0) };
        match sym {
            k::KEY_Escape => {
                if self.armed.is_some() {
                    self.armed = None;
                } else {
                    self.quit = true;
                }
            }
            k::KEY_Left => self.move_sel(0, -1),
            k::KEY_Right => self.move_sel(0, 1),
            k::KEY_Up => self.move_sel(-1, 0),
            k::KEY_Down => self.move_sel(1, 0),
            k::KEY_Return | k::KEY_KP_Enter => self.activate(cur),
            _ => match utf8.as_str() {
                "q" => self.quit = true,
                "h" => self.move_sel(0, -1),
                "l" => self.move_sel(0, 1),
                "k" => self.move_sel(-1, 0),
                "j" => self.move_sel(1, 0),
                "g" => self.sel = (0, 0),
                "n" => self.activate(Kind::NewWin(self.sel.0)),
                "N" => {
                    let _ = Command::new("tmux").args(["new-session", "-d", "-s", &format!("nori-{}", std::process::id() % 10000 + self.data.len() as u32)]).status();
                    self.reload();
                }
                "x" => self.destroy(cur),
                "X" => self.destroy(Kind::Header(self.sel.0)),
                _ => {}
            },
        }
        self.dirty = true;
    }

    fn draw_card(&self, cr: &Context, it: &Item, w: &Win, selected: bool, hot: bool, armed: bool, dragging: bool) {
        let p = &self.pal;
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        rrect(cr, it.x, it.y, it.w, it.h, 14.0);
        col(if armed { p.error } else if hot || selected { p.surface_hi } else { p.surface });
        let _ = cr.fill_preserve();
        if selected || w.active {
            col(if selected { p.primary } else { p.subtext });
            cr.set_line_width(if selected { 3.0 } else { 1.2 });
            let _ = cr.stroke();
        } else {
            cr.new_path();
        }
        let fg = if armed { p.on_primary } else { p.text };
        let sub = if armed { p.on_primary } else { p.subtext };
        let title = format!("{}  {}", w.idx, w.name);
        text_at(cr, &title, &self.font, it.x + 12.0, it.y + 8.0, 13.0, fg, if dragging { 0.4 } else { 1.0 }, true, Anchor::Left, false);
        let meta = format!("{}{}", w.cmd, if w.panes > 1 { format!(" · {} painéis", w.panes) } else { String::new() });
        text_at(cr, &meta, &self.font, it.x + it.w - 12.0, it.y + 10.0, 10.5, sub, 0.9, false, Anchor::Right, false);
        // prévia do texto do painel
        cr.save().ok();
        cr.rectangle(it.x + 10.0, it.y + 30.0, it.w - 20.0, it.h - 38.0);
        cr.clip();
        for (i, l) in w.preview.iter().enumerate() {
            text_at(cr, l, "monospace", it.x + 12.0, it.y + 32.0 + i as f64 * 14.0, 10.5, fg, 0.78, false, Anchor::Left, false);
        }
        if w.preview.is_empty() {
            text_at(cr, "(vazio)", &self.font, it.x + it.w / 2.0, it.y + it.h / 2.0 - 4.0, 12.0, sub, 0.5, false, Anchor::Center, false);
        }
        cr.restore().ok();
    }

    fn draw(&mut self) {
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        col(p.bg);
        let _ = cr.paint();
        let moving = self.drag.filter(|d| d.3);
        for it in self.items() {
            if it.y + it.h < -4.0 || it.y > self.sh + 4.0 {
                continue;
            }
            let armed_here = self.armed.is_some_and(|(k, _)| k == it.kind);
            match it.kind {
                Kind::Header(si) => {
                    let s = &self.data[si];
                    let is_drop = moving.is_some_and(|d| d.0 != si && self.session_at(self.ptr.0, self.ptr.1) == Some(si));
                    if is_drop {
                        rrect(&cr, it.x - 8.0, it.y - 6.0, it.w + 16.0, it.h + 8.0, 12.0);
                        cr.set_source_rgba(p.primary[0], p.primary[1], p.primary[2], 0.25);
                        let _ = cr.fill();
                    }
                    let tag = if s.attached > 0 { "● conectada".to_string() } else { "○ sem terminal".to_string() };
                    text_at(&cr, &format!("󰙀  {}", s.name), &font, it.x, it.y + 6.0, 17.0, if armed_here { p.error } else { p.text }, 1.0, true, Anchor::Left, false);
                    text_at(&cr, &format!("{} · {} janela{}", tag, s.wins.len(), if s.wins.len() == 1 { "" } else { "s" }), &font, it.x + it.w, it.y + 10.0, 12.0, p.subtext, 1.0, false, Anchor::Right, false);
                    if armed_here {
                        text_at(&cr, "fechar a sessão? x de novo confirma", &font, it.x + 260.0, it.y + 10.0, 12.0, p.error, 1.0, true, Anchor::Left, false);
                    }
                }
                Kind::Card(si, wi) => {
                    let selected = self.sel == (si, wi);
                    let dragging = moving.is_some_and(|d| d.0 == si && d.1 == wi);
                    self.draw_card(&cr, &it, &self.data[si].wins[wi], selected, self.hover == Some(it.kind), armed_here, dragging);
                }
                Kind::NewWin(_) => {
                    rrect(&cr, it.x, it.y, it.w, it.h, 14.0);
                    cr.set_source_rgba(p.subtext[0], p.subtext[1], p.subtext[2], if self.hover == Some(it.kind) { 0.35 } else { 0.18 });
                    cr.set_line_width(1.5);
                    cr.set_dash(&[6.0, 5.0], 0.0);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                    text_at(&cr, "＋ nova janela", &font, it.x + it.w / 2.0, it.y + it.h / 2.0 - 8.0, 13.0, p.subtext, 0.9, false, Anchor::Center, false);
                }
            }
        }
        // janela em arrasto, ao redor do cursor
        if let Some((si, wi, _, true)) = self.drag {
            if let Some(w) = self.data.get(si).and_then(|s| s.wins.get(wi)) {
                let it = Item { kind: Kind::Card(si, wi), x: self.ptr.0 - CARD_W * 0.35, y: self.ptr.1 - CARD_H * 0.3, w: CARD_W * 0.7, h: CARD_H * 0.7 };
                self.draw_card(&cr, &it, w, true, false, false, false);
            }
        }
        let foot = match &self.msg {
            Some((m, t)) if t.elapsed() < Duration::from_secs(5) => m.clone(),
            _ => "clique vai à janela · arraste para outra sessão · n nova janela · N nova sessão · x fecha (2×) · Esc sai".into(),
        };
        text_at(&cr, &foot, &font, self.sw / 2.0, self.sh - 28.0, 12.0, p.subtext, 0.85, false, Anchor::Center, false);
        if self.data.is_empty() {
            text_at(&cr, "Nenhuma sessão do tmux. Abra um terminal com `nori tmux shell` ou rode `tmux`.", &font, self.sw / 2.0, self.sh / 2.0, 16.0, p.subtext, 1.0, false, Anchor::Center, false);
        }
        let _ = layout; // (mantém o import usado em testes futuros de medida)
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
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-tmuxview.pid")
}

/// Abre a visão geral do tmux; se já estiver aberta, fecha.
pub fn run() -> Result<()> {
    let s = Settings::load()?;
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if pid != std::process::id() as i32
            && std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false)
            && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("overview") && c.contains("tmux")).unwrap_or(false)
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
    if let Some((sess, idx)) = r? {
        go(&s, &sess, idx);
    }
    Ok(())
}

fn run_inner(s: &Settings) -> Result<Option<(String, u32)>> {
    if !crate::tmuxcfg::tmux_present() {
        bail!("o tmux não está instalado");
    }
    let data = load();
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
    let (pm, _) = palette::resolve(s)?;
    let pal = Pal {
        bg: rgb(&pm, "bg", "#181825"),
        surface: rgb(&pm, "surface", "#313244"),
        surface_hi: rgb(&pm, "surface_hi", "#45475a"),
        text: rgb(&pm, "text", "#cdd6f4"),
        subtext: rgb(&pm, "subtext", "#a6adc8"),
        primary: rgb(&pm, "primary", "#cba6f7"),
        on_primary: rgb(&pm, "on_primary", "#181825"),
        error: rgb(&pm, "error", "#f38ba8"),
    };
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
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-tmuxview\0SerpTmuxView\0")?;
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
    let mut app = App {
        conn,
        win,
        gc,
        sw: mw as f64,
        sh: mh as f64,
        pal,
        font: s.fonts.ui.clone(),
        frame: ImageSurface::create(Format::Rgb24, mw, mh)?,
        s: s.clone(),
        data,
        sel: (0, 0),
        scroll: 0.0,
        hover: None,
        drag: None,
        ptr: (0.0, 0.0),
        armed: None,
        msg: None,
        xstate,
        go_to: None,
        quit: false,
        dirty: true,
    };
    // começa na janela ativa da primeira sessão com terminal
    if let Some((si, sess)) = app.data.iter().enumerate().find(|(_, s)| s.attached > 0) {
        app.sel = (si, sess.wins.iter().position(|w| w.active).unwrap_or(0));
    }
    let _ = &app.s;
    let mut moved = Instant::now();
    while !app.quit {
        while let Some(ev) = app.conn.poll_for_event()? {
            match ev {
                Event::KeyPress(e) => app.key(e.detail as u32),
                Event::KeyRelease(e) => {
                    app.xstate.update_key(xkb::Keycode::new(e.detail as u32), xkb::KeyDirection::Up);
                }
                Event::ButtonPress(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    match e.detail {
                        1 => match app.at(x, y) {
                            Some(Kind::Card(si, wi)) => {
                                app.sel = (si, wi);
                                app.drag = Some((si, wi, (x, y), false));
                            }
                            Some(k @ Kind::NewWin(_)) => app.activate(k),
                            Some(Kind::Header(si)) => app.sel = (si, app.sel.1.min(app.data[si].wins.len().saturating_sub(1))),
                            None => app.quit = true,
                        },
                        4 => app.scroll = (app.scroll - 70.0).max(0.0),
                        5 => app.scroll = (app.scroll + 70.0).min((app.total_h() - app.sh + 40.0).max(0.0)),
                        _ => {}
                    }
                    app.dirty = true;
                }
                Event::ButtonRelease(e) if e.detail == 1 => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if let Some((si, wi, _, moving)) = app.drag.take() {
                        if moving {
                            if let Some(to) = app.session_at(x, y).filter(|t| *t != si) {
                                let src = format!("{}:{}", app.data[si].name, app.data[si].wins[wi].idx);
                                let dst = format!("{}:", app.data[to].name);
                                let ok = Command::new("tmux").args(["move-window", "-d", "-s", &src, "-t", &dst]).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
                                if ok {
                                    app.say(format!("janela movida para {}", app.data[to].name));
                                } else {
                                    app.say("não consegui mover a janela");
                                }
                                app.reload();
                            }
                        } else {
                            app.activate(Kind::Card(si, wi));
                        }
                    }
                    app.dirty = true;
                }
                Event::MotionNotify(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    app.ptr = (x, y);
                    if let Some((si, wi, (sx, sy), moving)) = app.drag {
                        if !moving && ((x - sx).powi(2) + (y - sy).powi(2)).sqrt() > 8.0 {
                            app.drag = Some((si, wi, (sx, sy), true));
                        }
                        app.dirty = true;
                    } else if moved.elapsed() > Duration::from_millis(16) {
                        moved = Instant::now();
                        let h = app.at(x, y);
                        if h != app.hover {
                            app.hover = h;
                            app.dirty = true;
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        if app.armed.is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(5)) {
            app.armed = None;
            app.dirty = true;
        }
        if app.dirty {
            app.draw();
            app.present()?;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = app.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
    let _ = app.conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let _ = app.conn.destroy_window(app.win);
    let _ = app.conn.flush();
    Ok(app.go_to.take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_sessoes_e_janelas() {
        let s = "nori-1\t1\nlogs\t0\n";
        let w = "nori-1\t0\tzsh\t1\t1\tzsh\nnori-1\t1\tvim\t0\t2\tnvim\nlogs\t0\ttail\t1\t1\ttail\nfantasma\t0\tx\t1\t1\tx\n";
        let v = parse(s, w);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].name.as_str(), v[0].attached, v[0].wins.len()), ("nori-1", 1, 2));
        assert!(v[0].wins[0].active && !v[0].wins[1].active);
        assert_eq!((v[0].wins[1].name.as_str(), v[0].wins[1].panes, v[0].wins[1].cmd.as_str()), ("vim", 2, "nvim"));
        assert_eq!(v[1].wins.len(), 1, "janela de sessão desconhecida é ignorada");
        assert!(parse("", "").is_empty());
        assert!(parse("linha sem tab\n", "").is_empty());
    }

    #[test]
    fn previa_pega_as_ultimas_linhas_uteis() {
        let t = "um\ndois\n\n\ntres   \n\n\n";
        assert_eq!(preview_lines(t), ["um", "dois", "", "", "tres"]);
        let longo: String = (0..30).map(|i| format!("l{i}\n")).collect();
        let p = preview_lines(&longo);
        assert_eq!(p.len(), PREVIEW_LINES);
        assert_eq!(p.last().unwrap(), "l29");
        assert_eq!(preview_lines(&"x".repeat(100))[0].chars().count(), PREVIEW_COLS);
        assert!(preview_lines("\n\n").is_empty());
    }

    #[test]
    fn grade_de_cartoes_cabe_na_largura_e_nao_se_sobrepoe() {
        let (it, total) = flow(&[3, 0, 9], 1920.0);
        assert!(total > 400.0);
        for (_, _, x, _, w, _) in &it {
            assert!(x + w <= 1920.0 - 48.0 + 0.1);
        }
        // cabeçalho + (janelas + botão "+") por sessão
        assert_eq!(it.len(), (1 + 4) + (1 + 1) + (1 + 10));
        for i in 0..it.len() {
            for j in i + 1..it.len() {
                let (a, b) = (it[i], it[j]);
                let apart = a.2 + a.4 <= b.2 || b.2 + b.4 <= a.2 || a.3 + a.5 <= b.3 || b.3 + b.5 <= a.3;
                assert!(apart, "{i} e {j} se sobrepõem");
            }
        }
        // tela estreita: uma coluna só
        let (narrow, _) = flow(&[2], 400.0);
        assert!(narrow.iter().filter(|e| e.1.is_some()).all(|e| (e.2 - 48.0).abs() < 0.1));
    }
}
