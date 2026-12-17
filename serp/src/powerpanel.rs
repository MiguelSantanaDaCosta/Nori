// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Menu de energia (Super+Shift+E, botão de energia da barra): bloquear, suspender, hibernar, encerrar a sessão, reiniciar e desligar,
//! no mesmo estilo da central de controle (Super+C), com a Nori reagindo: dorme ao passar sobre suspender/desligar e fica brava
//! quando você arma uma ação que fecha tudo.
//!
//! As ações que encerram a sessão (encerrar, reiniciar, desligar, hibernar) pedem um segundo clique/Enter para confirmar (e avisam
//! quantas janelas estão abertas); o aviso some sozinho depois de alguns segundos. Dá para desligar isso em *Menu de energia*.
//!
//! Mouse: clique num cartão · Teclado: setas, Enter, ou a letra do cartão (L S H E R P) · Esc fecha.
use crate::lockui::{Anchor, Rgb, kb_names, rrect, text_at};
use crate::{config::Settings, palette, paths};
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

const W: f64 = 456.0;
const PAD: f64 = 20.0;
const HEAD_H: f64 = 92.0;
const GAP: f64 = 10.0;
const TILE_H: f64 = 96.0;
const FOOT_H: f64 = 44.0;
const ICONS: &str = "Symbols Nerd Font Mono";
const ARM_SECS: u64 = 5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Lock,
    Suspend,
    Hibernate,
    Logout,
    Reboot,
    Poweroff,
}

impl Act {
    pub fn label(self) -> &'static str {
        match self {
            Act::Lock => "Bloquear",
            Act::Suspend => "Suspender",
            Act::Hibernate => "Hibernar",
            Act::Logout => "Encerrar sessão",
            Act::Reboot => "Reiniciar",
            Act::Poweroff => "Desligar",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Act::Lock => "󰌾",
            Act::Suspend => "󰤄",
            Act::Hibernate => "󰒲",
            Act::Logout => "󰍃",
            Act::Reboot => "󰜉",
            Act::Poweroff => "󰐥",
        }
    }
    pub fn key(self) -> char {
        match self {
            Act::Lock => 'l',
            Act::Suspend => 's',
            Act::Hibernate => 'h',
            Act::Logout => 'e',
            Act::Reboot => 'r',
            Act::Poweroff => 'p',
        }
    }
    /// Pede confirmação? (fecham a sessão ou desligam tudo)
    pub fn needs_confirm(self) -> bool {
        matches!(self, Act::Logout | Act::Reboot | Act::Poweroff | Act::Hibernate)
    }
    /// A Nori dorme ao passar sobre estes.
    pub fn sleepy(self) -> bool {
        matches!(self, Act::Suspend | Act::Hibernate | Act::Poweroff)
    }
}

/// Ações exibidas (a hibernação só aparece se o sistema a suporta).
pub fn actions(can_hibernate: bool) -> Vec<Act> {
    let mut v = vec![Act::Lock, Act::Suspend];
    if can_hibernate {
        v.push(Act::Hibernate);
    }
    v.extend([Act::Logout, Act::Reboot, Act::Poweroff]);
    v
}

/// "no ar há 3 h 12 min" a partir dos segundos de /proc/uptime.
pub fn uptime_text(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, (secs / 3600) % 24, (secs / 60) % 60);
    if d > 0 {
        format!("no ar há {d} d {h} h")
    } else if h > 0 {
        format!("no ar há {h} h {m:02} min")
    } else {
        format!("no ar há {m} min")
    }
}

pub fn windows_text(n: usize) -> String {
    match n {
        0 => "nenhuma janela aberta".into(),
        1 => "1 janela aberta".into(),
        n => format!("{n} janelas abertas"),
    }
}

fn sh(prog: &str, args: &[&str]) -> String {
    Command::new(prog).args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Executa a ação (depois da janela fechar).
fn perform(a: Act, lock_before_suspend: bool) {
    let root = paths::root();
    match a {
        Act::Lock => {
            let _ = Command::new(root.join("scripts/lock.sh")).stdin(Stdio::null()).spawn();
        }
        Act::Suspend | Act::Hibernate => {
            if lock_before_suspend {
                let _ = Command::new(root.join("scripts/lock.sh")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                std::thread::sleep(Duration::from_millis(900)); // a tela já está travada quando o sistema dormir
            }
            let _ = Command::new("systemctl").arg(if a == Act::Suspend { "suspend" } else { "hibernate" }).status();
        }
        Act::Logout => {
            let _ = Command::new("bspc").arg("quit").status();
        }
        Act::Reboot => {
            let _ = Command::new("systemctl").arg("reboot").status();
        }
        Act::Poweroff => {
            let _ = Command::new("systemctl").arg("poweroff").status();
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
    on_error: Rgb,
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

fn tile_rect(i: usize, n: usize) -> (f64, f64, f64, f64) {
    let cols = 3usize;
    let _ = n;
    let tw = (W - 2.0 * PAD - (cols as f64 - 1.0) * GAP) / cols as f64;
    (PAD + (i % cols) as f64 * (tw + GAP), HEAD_H + (i / cols) as f64 * (TILE_H + GAP), tw, TILE_H)
}

fn height(n: usize) -> f64 {
    let rows = n.div_ceil(3) as f64;
    HEAD_H + rows * TILE_H + (rows - 1.0) * GAP + FOOT_H + 6.0
}

struct App {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    h: f64,
    frame: ImageSurface,
    pal: Pal,
    font: String,
    acts: Vec<Act>,
    sel: usize,
    /// ação armada (esperando a confirmação) e desde quando
    armed: Option<(usize, Instant)>,
    confirm: bool,
    user: String,
    uptime: String,
    wins: usize,
    nori: Option<(String, ImageSurface)>,
    xstate: xkb::State,
    chosen: Option<Act>,
    quit: bool,
    dirty: bool,
}

impl App {
    fn mood_file(&self) -> &'static str {
        if self.armed.is_some() {
            "nori-brava.png"
        } else if self.acts.get(self.sel).is_some_and(|a| a.sleepy()) {
            "nori-sono.png"
        } else {
            "nori.png"
        }
    }

    fn tile_at(&self, x: f64, y: f64) -> Option<usize> {
        (0..self.acts.len()).find(|&i| {
            let (tx, ty, tw, th) = tile_rect(i, self.acts.len());
            x >= tx && x <= tx + tw && y >= ty && y <= ty + th
        })
    }

    /// Escolhe uma ação: as que pedem confirmação ficam "armadas" no primeiro toque.
    fn choose(&mut self, i: usize) {
        let a = self.acts[i];
        self.sel = i;
        if self.confirm && a.needs_confirm() && !self.armed.is_some_and(|(j, _)| j == i) {
            self.armed = Some((i, Instant::now()));
        } else {
            self.chosen = Some(a);
            self.quit = true;
        }
        self.dirty = true;
    }

    fn key(&mut self, kc: u32) {
        use xkbcommon::xkb::keysyms as k;
        let code = xkb::Keycode::new(kc);
        let sym = self.xstate.key_get_one_sym(code).raw();
        let utf8 = self.xstate.key_get_utf8(code);
        self.xstate.update_key(code, xkb::KeyDirection::Down);
        let n = self.acts.len();
        let prev = self.sel;
        let nav = matches!(sym, k::KEY_Left | k::KEY_Right | k::KEY_Tab | k::KEY_Up | k::KEY_Down);
        match sym {
            k::KEY_Escape => {
                if self.armed.is_some() {
                    self.armed = None;
                } else {
                    self.quit = true;
                }
            }
            k::KEY_Left => self.sel = (self.sel + n - 1) % n,
            k::KEY_Right | k::KEY_Tab => self.sel = (self.sel + 1) % n,
            k::KEY_Up => self.sel = if self.sel >= 3 { self.sel - 3 } else { self.sel },
            k::KEY_Down => self.sel = if self.sel + 3 < n { self.sel + 3 } else { self.sel },
            k::KEY_Return | k::KEY_KP_Enter => {
                let s = self.sel;
                self.choose(s);
            }
            _ => {
                if let Some(c) = utf8.chars().next().map(|c| c.to_ascii_lowercase()) {
                    if let Some(i) = self.acts.iter().position(|a| a.key() == c) {
                        self.choose(i);
                    }
                }
            }
        }
        if nav && self.sel != prev {
            self.armed = None; // navegou para outro cartão: desarma
        }
        self.dirty = true;
    }

    fn draw(&mut self) {
        // humor da Nori
        let f = self.mood_file();
        if self.nori.as_ref().map(|(n, _)| n.as_str()) != Some(f) {
            self.nori = image::open(paths::root().join("generated").join(f)).ok().and_then(|i| crate::clippick::bgra(&i.to_rgba8())).map(|s| (f.to_string(), s));
        }
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        col(p.bg);
        let _ = cr.paint();
        // cabeçalho
        if let Some((_, img)) = &self.nori {
            cr.save().ok();
            cr.arc(PAD + 32.0, PAD + 32.0, 32.0, 0.0, std::f64::consts::TAU);
            cr.clip();
            cr.translate(PAD, PAD);
            let k = 64.0 / img.width().max(1) as f64;
            cr.scale(k, k);
            let _ = cr.set_source_surface(img, 0.0, 0.0);
            let _ = cr.paint();
            cr.restore().ok();
        }
        let title = match self.armed {
            Some((i, _)) => format!("{}? Tem certeza?", self.acts[i].label()),
            None => format!("Até logo, {}?", self.user),
        };
        text_at(&cr, &title, &font, PAD + 80.0, PAD + 6.0, 18.0, if self.armed.is_some() { p.error } else { p.text }, 1.0, true, Anchor::Left, false);
        text_at(&cr, &format!("{} · {}", self.uptime, windows_text(self.wins)), &font, PAD + 80.0, PAD + 34.0, 12.0, p.subtext, 1.0, false, Anchor::Left, false);
        // cartões
        let n = self.acts.len();
        for (i, a) in self.acts.iter().enumerate() {
            let (x, y, w, h) = tile_rect(i, n);
            let armed = self.armed.is_some_and(|(j, _)| j == i);
            let selected = i == self.sel;
            rrect(&cr, x, y, w, h, 18.0);
            col(if armed { p.error } else if selected { p.primary } else { p.surface });
            let _ = cr.fill();
            let (fg, fg2) = if armed { (p.on_error, p.on_error) } else if selected { (p.on_primary, p.on_primary) } else { (p.text, p.subtext) };
            text_at(&cr, a.icon(), ICONS, x + w / 2.0, y + 16.0, 30.0, fg, 1.0, false, Anchor::Center, false);
            text_at(&cr, if armed { "Confirmar" } else { a.label() }, &font, x + w / 2.0, y + 58.0, 13.0, fg, 1.0, true, Anchor::Center, false);
            text_at(&cr, &a.key().to_ascii_uppercase().to_string(), &font, x + w - 12.0, y + 8.0, 10.0, fg2, 0.7, false, Anchor::Right, false);
            // barra de tempo da confirmação
            if let Some((j, t)) = self.armed {
                if j == i {
                    let f = 1.0 - (t.elapsed().as_secs_f64() / ARM_SECS as f64).min(1.0);
                    rrect(&cr, x + 16.0, y + h - 14.0, (w - 32.0) * f, 4.0, 2.0);
                    cr.set_source_rgba(p.on_error[0], p.on_error[1], p.on_error[2], 0.8);
                    let _ = cr.fill();
                }
            }
        }
        let hint = if self.armed.is_some() { "Enter ou clique de novo confirma · Esc cancela" } else { "setas escolhem · Enter · L S H E R P · Esc fecha" };
        text_at(&cr, hint, &font, W / 2.0, self.h - FOOT_H + 12.0, 11.0, p.subtext, 0.85, false, Anchor::Center, false);
    }

    fn present(&mut self) -> Result<()> {
        self.frame.flush();
        let stride = self.frame.stride() as usize;
        let data = self.frame.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
        let row = W as usize * 4;
        let per = (self.conn.maximum_request_bytes().saturating_sub(64) / row).max(1);
        let depth = self.conn.setup().roots[0].root_depth;
        let mut y = 0usize;
        while y < self.h as usize {
            let n = per.min(self.h as usize - y);
            let mut buf = Vec::with_capacity(n * row);
            for k in 0..n {
                buf.extend_from_slice(&data[(y + k) * stride..(y + k) * stride + row]);
            }
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.win, self.gc, W as u16, n as u16, 0, y as i16, 0, depth, &buf)?;
            y += n;
        }
        self.conn.flush()?;
        self.dirty = false;
        Ok(())
    }
}

fn pid_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-power.pid")
}

/// Abre o menu; se já estiver aberto, fecha (o mesmo atalho abre e fecha).
pub fn run() -> Result<()> {
    let s = Settings::load()?;
    std::thread::spawn(|| crate::sound::event("power_menu"));
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if pid != std::process::id() as i32
            && std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false)
            && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("power")).unwrap_or(false)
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
    if let Some(a) = r? {
        perform(a, s.power.lock_before_suspend);
    }
    Ok(())
}

fn run_inner(s: &Settings) -> Result<Option<Act>> {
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
    let can_hib = sh("systemctl", &["can-hibernate"]) == "yes";
    let acts = actions(can_hib);
    let h = height(acts.len()).ceil();
    let (px, py) = (mx + (mw - W as i32) / 2, my + (mh - h as i32) / 2);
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
        on_error: rgb(&pm, "on_error", "#181825"),
    };
    let _ = pal.surface_hi;
    let win = conn.generate_id()?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        win,
        root,
        px as i16,
        py as i16,
        W as u16,
        h as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
    )?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-power\0SerpPower\0")?;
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
    let _ = conn.grab_pointer(true, win, EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, x11rb::NONE, x11rb::CURRENT_TIME)?.reply();
    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let kn = kb_names();
    let keymap = xkb::Keymap::new_from_names(&ctx, &kn.rules, &kn.model, &kn.layout, &kn.variant, if kn.options.is_empty() { None } else { Some(kn.options.clone()) }, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .or_else(|| xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS))
        .context("não consegui montar o mapa de teclas")?;
    let xstate = xkb::State::new(&keymap);
    let up = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split_whitespace().next().and_then(|x| x.parse::<f64>().ok())).unwrap_or(0.0) as u64;
    let wins = sh("bspc", &["query", "-N", "-n", ".window"]).lines().filter(|l| !l.trim().is_empty()).count();
    let mut app = App {
        conn,
        win,
        gc,
        h,
        frame: ImageSurface::create(Format::Rgb24, W as i32, h as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        acts,
        sel: 0,
        armed: None,
        confirm: s.power.confirm,
        user: std::env::var("USER").unwrap_or_else(|_| "você".into()),
        uptime: uptime_text(up),
        wins,
        nori: None,
        xstate,
        chosen: None,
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
                    if x < 0.0 || y < 0.0 || x > W || y > h {
                        app.quit = true;
                    } else if let Some(i) = app.tile_at(x, y) {
                        app.choose(i);
                    }
                }
                Event::MotionNotify(e) => {
                    if moved.elapsed() > Duration::from_millis(16) {
                        moved = Instant::now();
                        if let Some(i) = app.tile_at(e.event_x as f64, e.event_y as f64) {
                            if i != app.sel {
                                app.sel = i;
                                app.armed = None;
                                app.dirty = true;
                            }
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        if let Some((_, t)) = app.armed {
            if t.elapsed() > Duration::from_secs(ARM_SECS) {
                app.armed = None; // a confirmação expirou
            }
            app.dirty = true;
        }
        if app.dirty {
            app.draw();
            app.present()?;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let _ = app.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
    let _ = app.conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let _ = app.conn.destroy_window(app.win);
    let _ = app.conn.flush();
    Ok(app.chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acoes_com_e_sem_hibernacao() {
        assert_eq!(actions(false).len(), 5);
        assert_eq!(actions(true).len(), 6);
        assert!(!actions(false).contains(&Act::Hibernate) && actions(true).contains(&Act::Hibernate));
        // as letras de atalho não se repetem
        let ks: Vec<char> = actions(true).iter().map(|a| a.key()).collect();
        for (i, a) in ks.iter().enumerate() {
            assert!(!ks[i + 1..].contains(a), "letra repetida: {a}");
        }
    }

    #[test]
    fn confirmacao_so_nas_destrutivas() {
        assert!(!Act::Lock.needs_confirm() && !Act::Suspend.needs_confirm());
        assert!(Act::Logout.needs_confirm() && Act::Reboot.needs_confirm() && Act::Poweroff.needs_confirm() && Act::Hibernate.needs_confirm());
        assert!(Act::Poweroff.sleepy() && Act::Suspend.sleepy() && !Act::Logout.sleepy());
    }

    #[test]
    fn textos() {
        assert_eq!(uptime_text(125), "no ar há 2 min");
        assert_eq!(uptime_text(3 * 3600 + 12 * 60), "no ar há 3 h 12 min");
        assert_eq!(uptime_text(2 * 86400 + 5 * 3600), "no ar há 2 d 5 h");
        assert_eq!(windows_text(0), "nenhuma janela aberta");
        assert_eq!(windows_text(1), "1 janela aberta");
        assert_eq!(windows_text(7), "7 janelas abertas");
    }

    #[test]
    fn geometria_dos_cartoes() {
        for n in [5usize, 6] {
            let h = height(n);
            for i in 0..n {
                let (x, y, w, th) = tile_rect(i, n);
                assert!(x >= PAD && x + w <= W - PAD + 0.01 && y + th <= h - FOOT_H + 0.01, "{n}/{i}");
            }
        }
    }
}
