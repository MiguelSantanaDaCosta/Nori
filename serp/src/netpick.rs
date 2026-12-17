// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Seletores de Wi-Fi e de Bluetooth (clique no ícone da barra, ou o "›" do cartão na central de controle).
//!
//! Wi-Fi: redes ao alcance com sinal e cadeado, conectar com um clique (redes salvas e abertas na hora; as novas pedem a senha
//! aqui mesmo), desconectar, esquecer e ligar/desligar o rádio. Bluetooth: dispositivos conhecidos e os que aparecem na busca, com
//! conectar, desconectar, parear e esquecer. Usa `nmcli` e `bluetoothctl`; tudo roda em segundo plano, então a janela nunca trava.
//!
//! Teclas: ↑/↓ escolhem · Enter conecta/desconecta · Delete esquece · Esc fecha (ou cancela a senha). Clicar fora fecha.
use crate::lockui::{Anchor, Rgb, kb_names, rrect, text_at};
use crate::{config::Settings, palette};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

const W: f64 = 380.0;
const PAD: f64 = 16.0;
const HEAD_H: f64 = 62.0;
const ROW_H: f64 = 54.0;
const ROWS: usize = 7;
const FOOT_H: f64 = 34.0;
const ICONS: &str = "Symbols Nerd Font Mono";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Wifi,
    Bt,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Item {
    /// SSID ou endereço MAC
    pub id: String,
    pub name: String,
    pub sub: String,
    pub icon: String,
    pub active: bool,
    /// rede salva / dispositivo pareado
    pub known: bool,
    pub secure: bool,
}

enum Ev {
    List(Vec<Item>, bool),
    Status(String),
    Scanning(bool),
}

// ───────────────────────── leitura ─────────────────────────
fn out(prog: &str, args: &[&str]) -> String {
    Command::new(prog).args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

pub fn signal_icon(sig: u32) -> &'static str {
    match sig {
        0..=19 => "󰤯",
        20..=39 => "󰤟",
        40..=59 => "󰤢",
        60..=79 => "󰤥",
        _ => "󰤨",
    }
}

/// `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY dev wifi list` + nomes das redes salvas -> itens (uma linha por SSID, a mais forte).
pub fn parse_wifi(list: &str, saved: &str) -> Vec<Item> {
    let known: Vec<String> = saved
        .lines()
        .filter_map(|l| {
            let f = crate::devtools::split_nm(l);
            (f.get(1).map(|t| t.contains("wireless") || t == "wifi").unwrap_or(false)).then(|| f[0].clone())
        })
        .collect();
    let mut v: Vec<(Item, u32)> = vec![];
    for l in list.lines() {
        let f = crate::devtools::split_nm(l);
        if f.len() < 4 || f[1].is_empty() {
            continue;
        }
        let (active, ssid, sig, sec) = (f[0] == "*", f[1].clone(), f[2].parse::<u32>().unwrap_or(0), f[3].clone());
        let secure = !(sec.is_empty() || sec == "--");
        if let Some((it, s)) = v.iter_mut().find(|(i, _)| i.id == ssid) {
            if active {
                it.active = true;
            }
            if sig > *s {
                *s = sig;
                it.icon = signal_icon(sig).into();
            }
            continue;
        }
        let is_known = known.contains(&ssid);
        let sub = format!("{}{}", if secure { sec.split_whitespace().last().unwrap_or("protegida") } else { "aberta" }, if is_known { " · salva" } else { "" });
        v.push((Item { id: ssid.clone(), name: ssid, sub, icon: signal_icon(sig).into(), active, known: is_known, secure }, sig));
    }
    v.sort_by(|a, b| b.0.active.cmp(&a.0.active).then(b.0.known.cmp(&a.0.known)).then(b.1.cmp(&a.1)));
    v.into_iter().map(|(i, _)| i).collect()
}

pub fn bt_icon(kind: &str) -> &'static str {
    let k = kind.to_lowercase();
    if k.contains("headset") || k.contains("headphone") {
        "󰋋"
    } else if k.contains("mouse") {
        "󰍽"
    } else if k.contains("keyboard") {
        "󰌌"
    } else if k.contains("phone") {
        "󰏲"
    } else if k.contains("speaker") || k.contains("audio") {
        "󰓃"
    } else if k.contains("gaming") || k.contains("joystick") {
        "󰊴"
    } else if k.contains("computer") {
        "󰟀"
    } else {
        "󰂯"
    }
}

/// `bluetoothctl info MAC` -> (pareado, conectado, ícone, bateria)
pub fn parse_bt_info(info: &str) -> (bool, bool, String, Option<u32>) {
    let get = |k: &str| info.lines().find_map(|l| l.trim().strip_prefix(k).map(|v| v.trim().to_string()));
    let yes = |k: &str| get(k).map(|v| v.starts_with("yes")).unwrap_or(false);
    let bat = get("Battery Percentage:").and_then(|v| v.split_whitespace().nth(1).map(|x| x.trim_matches(|c| c == '(' || c == ')').to_string())).and_then(|x| x.parse().ok());
    (yes("Paired:"), yes("Connected:"), get("Icon:").unwrap_or_default(), bat)
}

fn read_wifi() -> (Vec<Item>, bool) {
    let on = out("nmcli", &["radio", "wifi"]).trim() == "enabled";
    if !on {
        return (vec![], false);
    }
    let list = out("nmcli", &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "dev", "wifi", "list"]);
    let saved = out("nmcli", &["-t", "-f", "NAME,TYPE", "con", "show"]);
    (parse_wifi(&list, &saved), true)
}

fn read_bt() -> (Vec<Item>, bool) {
    let on = out("bluetoothctl", &["show"]).contains("Powered: yes");
    if !on {
        return (vec![], false);
    }
    let mut v = vec![];
    for l in out("bluetoothctl", &["devices"]).lines() {
        let mut p = l.splitn(3, ' ');
        let (Some("Device"), Some(mac), Some(name)) = (p.next(), p.next(), p.next()) else { continue };
        // aparelhos anônimos (só o MAC no nome) poluem a lista de busca: só entram se já forem conhecidos
        let anon = name.replace('-', ":") == mac;
        let (paired, connected, icon, bat) = parse_bt_info(&out("bluetoothctl", &["info", mac]));
        if anon && !paired {
            continue;
        }
        let sub = match (connected, paired, bat) {
            (true, _, Some(b)) => format!("Conectado · {b}%"),
            (true, _, None) => "Conectado".into(),
            (false, true, _) => "Pareado".into(),
            _ => "Disponível".into(),
        };
        v.push(Item { id: mac.into(), name: name.into(), sub, icon: bt_icon(&icon).into(), active: connected, known: paired, secure: false });
    }
    v.sort_by(|a, b| b.active.cmp(&a.active).then(b.known.cmp(&a.known)).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    (v, true)
}

fn read(kind: Kind) -> (Vec<Item>, bool) {
    // dados de exemplo (NORI_DEMO=1) para capturas de tela e documentação
    if std::env::var_os("NORI_DEMO").is_some() {
        let it = |id: &str, sub: &str, icon: &str, active: bool, known: bool, secure: bool| Item { id: id.into(), name: id.into(), sub: sub.into(), icon: icon.into(), active, known, secure };
        return match kind {
            Kind::Wifi => (vec![it("Casa 5G", "WPA2 · salva", "󰤨", true, true, true), it("Casa 2.4G", "WPA2 · salva", "󰤥", false, true, true), it("Café do Centro", "aberta", "󰤢", false, false, false), it("Vizinho_Net", "WPA2", "󰤟", false, false, true)], true),
            Kind::Bt => (vec![it("Fones Nori", "Conectado · 82%", "󰋋", true, true, false), it("Teclado MX", "Pareado", "󰌌", false, true, false), it("Mouse sem fio", "Pareado", "󰍽", false, true, false), it("Caixa de som", "Disponível", "󰓃", false, false, false)], true),
        };
    }
    match kind {
        Kind::Wifi => read_wifi(),
        Kind::Bt => read_bt(),
    }
}

// ───────────────────────── ações ─────────────────────────
fn run_status(tx: &Sender<Ev>, kind: Kind, label: &str, prog: &str, args: Vec<String>, stdin: Option<String>) {
    let (tx, label, prog) = (tx.clone(), label.to_string(), prog.to_string());
    std::thread::spawn(move || {
        let _ = tx.send(Ev::Status(format!("{label}…")));
        let mut c = Command::new(&prog);
        c.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        let res = c.spawn().and_then(|mut ch| {
            if let (Some(txt), Some(si)) = (stdin, ch.stdin.as_mut()) {
                let _ = si.write_all(txt.as_bytes());
            }
            drop(ch.stdin.take());
            ch.wait_with_output()
        });
        let msg = match res {
            Ok(o) if o.status.success() => format!("{label}: ok"),
            Ok(o) => {
                let e = String::from_utf8_lossy(if o.stderr.is_empty() { &o.stdout } else { &o.stderr }).lines().next().unwrap_or("falhou").trim().to_string();
                format!("{label}: {}", e.chars().take(60).collect::<String>())
            }
            Err(e) => format!("{label}: {e}"),
        };
        let _ = tx.send(Ev::Status(msg));
        std::thread::sleep(Duration::from_millis(500));
        let (items, on) = read(kind);
        let _ = tx.send(Ev::List(items, on));
    });
}

fn start_scan(kind: Kind, tx: &Sender<Ev>) {
    let tx = tx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(Ev::Scanning(true));
        match kind {
            Kind::Wifi => {
                let _ = Command::new("nmcli").args(["dev", "wifi", "rescan"]).stderr(Stdio::null()).status();
                std::thread::sleep(Duration::from_secs(4));
            }
            Kind::Bt => {
                let _ = Command::new("bluetoothctl").args(["--timeout", "10", "scan", "on"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
        }
        let _ = tx.send(Ev::Scanning(false));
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
    on_primary: Rgb,
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Power,
    Scan,
    Row(usize),
    Forget(usize),
}

struct App {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    h: f64,
    frame: ImageSurface,
    pal: Pal,
    font: String,
    kind: Kind,
    items: Vec<Item>,
    powered: bool,
    scanning: bool,
    status: Option<(String, Instant)>,
    sel: usize,
    scroll: usize,
    /// linha que está pedindo senha (Wi-Fi) e o texto digitado
    pw_row: Option<usize>,
    pw: String,
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    xstate: xkb::State,
    hover: Option<Hit>,
    quit: bool,
    dirty: bool,
}

impl App {
    fn title(&self) -> &'static str {
        match self.kind {
            Kind::Wifi => "Wi-Fi",
            Kind::Bt => "Bluetooth",
        }
    }

    fn row_y(&self, i: usize) -> f64 {
        HEAD_H + (i - self.scroll) as f64 * ROW_H
    }

    fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        if y < HEAD_H {
            if x > W - PAD - 64.0 && x < W - PAD && y > 14.0 && y < 48.0 {
                return Some(Hit::Power);
            }
            if x > W - PAD - 112.0 && x <= W - PAD - 72.0 && y > 14.0 && y < 48.0 {
                return Some(Hit::Scan);
            }
            return None;
        }
        let i = self.scroll + ((y - HEAD_H) / ROW_H) as usize;
        if (y - HEAD_H) / ROW_H < ROWS as f64 && i < self.items.len() {
            if self.items[i].known && x > W - PAD - 40.0 {
                return Some(Hit::Forget(i));
            }
            return Some(Hit::Row(i));
        }
        None
    }

    /// Ajusta a altura da janela ao conteúdo (3 a 7 linhas, mais o campo de senha quando aparece).
    fn fit(&mut self) -> Result<()> {
        let rows = self.items.len().clamp(3, ROWS) as f64;
        let extra = if self.pw_row.is_some() { 44.0 } else { 0.0 };
        let want = (HEAD_H + rows * ROW_H + FOOT_H + 4.0 + extra).ceil();
        if (want - self.h).abs() > 0.5 {
            self.h = want;
            self.frame = ImageSurface::create(Format::Rgb24, W as i32, want as i32)?;
            self.conn.configure_window(self.win, &ConfigureWindowAux::new().height(want as u32))?;
            self.dirty = true;
        }
        Ok(())
    }

    fn say(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), Instant::now()));
        self.dirty = true;
    }

    fn activate(&mut self, i: usize) {
        let Some(it) = self.items.get(i).cloned() else { return };
        self.sel = i;
        match self.kind {
            Kind::Wifi => {
                if it.active {
                    run_status(&self.tx, self.kind, &format!("Desconectando de {}", it.name), "nmcli", vec!["con".into(), "down".into(), "id".into(), it.id.clone()], None);
                } else if it.known || !it.secure {
                    let args = if it.known { vec!["con".into(), "up".into(), "id".into(), it.id.clone()] } else { vec!["dev".into(), "wifi".into(), "connect".into(), it.id.clone()] };
                    run_status(&self.tx, self.kind, &format!("Conectando a {}", it.name), "nmcli", args, None);
                } else {
                    self.pw_row = Some(i);
                    self.pw.clear();
                    self.dirty = true;
                }
            }
            Kind::Bt => {
                let t = &self.tx;
                if it.active {
                    run_status(t, self.kind, &format!("Desconectando {}", it.name), "bluetoothctl", vec!["disconnect".into(), it.id.clone()], None);
                } else if it.known {
                    run_status(t, self.kind, &format!("Conectando a {}", it.name), "bluetoothctl", vec!["connect".into(), it.id.clone()], None);
                } else {
                    // pareia, confia e conecta, em sequência
                    let m = it.id.clone();
                    run_status(t, self.kind, &format!("Pareando {}", it.name), "sh", vec!["-c".into(), format!("bluetoothctl --timeout 25 pair {m} && bluetoothctl trust {m} && bluetoothctl --timeout 15 connect {m}")], None);
                }
            }
        }
    }

    fn forget(&mut self, i: usize) {
        let Some(it) = self.items.get(i).cloned() else { return };
        if !it.known {
            return;
        }
        match self.kind {
            Kind::Wifi => run_status(&self.tx, self.kind, &format!("Esquecendo {}", it.name), "nmcli", vec!["con".into(), "delete".into(), "id".into(), it.id], None),
            Kind::Bt => run_status(&self.tx, self.kind, &format!("Removendo {}", it.name), "bluetoothctl", vec!["remove".into(), it.id], None),
        }
    }

    fn toggle_power(&mut self) {
        self.powered = !self.powered;
        let on = if self.powered { "on" } else { "off" };
        match self.kind {
            Kind::Wifi => run_status(&self.tx, self.kind, if self.powered { "Ligando o Wi-Fi" } else { "Desligando o Wi-Fi" }, "nmcli", vec!["radio".into(), "wifi".into(), on.into()], None),
            Kind::Bt => run_status(&self.tx, self.kind, if self.powered { "Ligando o Bluetooth" } else { "Desligando o Bluetooth" }, "bluetoothctl", vec!["power".into(), on.into()], None),
        }
        if self.powered {
            start_scan(self.kind, &self.tx);
        }
        self.dirty = true;
    }

    fn submit_password(&mut self) {
        let Some(i) = self.pw_row.take() else { return };
        let Some(it) = self.items.get(i).cloned() else { return };
        // a senha vai pela entrada padrão (--ask), nunca pelos argumentos do processo (que outros usuários veriam no `ps`)
        let pw = std::mem::take(&mut self.pw);
        run_status(&self.tx, self.kind, &format!("Conectando a {}", it.name), "nmcli", vec!["--ask".into(), "dev".into(), "wifi".into(), "connect".into(), it.id], Some(format!("{pw}\n")));
        self.dirty = true;
    }

    fn key(&mut self, kc: u32) {
        use xkbcommon::xkb::keysyms as k;
        let code = xkb::Keycode::new(kc);
        let sym = self.xstate.key_get_one_sym(code);
        let utf8 = self.xstate.key_get_utf8(code);
        self.xstate.update_key(code, xkb::KeyDirection::Down);
        let n = self.items.len();
        if self.pw_row.is_some() {
            match sym.raw() {
                k::KEY_Escape => {
                    self.pw_row = None;
                    self.pw.clear();
                }
                k::KEY_Return | k::KEY_KP_Enter => self.submit_password(),
                k::KEY_BackSpace => {
                    self.pw.pop();
                }
                _ if !utf8.is_empty() && !utf8.chars().any(|c| c.is_control()) => self.pw.push_str(&utf8),
                _ => {}
            }
            self.dirty = true;
            return;
        }
        match sym.raw() {
            k::KEY_Escape => {
                log("fechou: Esc");
                self.quit = true
            }
            k::KEY_Down | k::KEY_Tab => self.sel = (self.sel + 1).min(n.saturating_sub(1)),
            k::KEY_Up | k::KEY_ISO_Left_Tab => self.sel = self.sel.saturating_sub(1),
            k::KEY_Return | k::KEY_KP_Enter => self.activate(self.sel),
            k::KEY_Delete => self.forget(self.sel),
            _ => {}
        }
        if self.sel < self.scroll {
            self.scroll = self.sel;
        } else if self.sel >= self.scroll + ROWS {
            self.scroll = self.sel + 1 - ROWS;
        }
        self.dirty = true;
    }

    fn draw(&mut self) {
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        col(p.bg);
        let _ = cr.paint();
        // cabeçalho
        text_at(&cr, if self.kind == Kind::Wifi { "󰖩" } else { "󰂯" }, ICONS, PAD, 16.0, 26.0, p.primary, 1.0, false, Anchor::Left, false);
        text_at(&cr, self.title(), &font, PAD + 40.0, 14.0, 18.0, p.text, 1.0, true, Anchor::Left, false);
        let sub = if !self.powered { "Desligado".to_string() } else if self.scanning { "Procurando…".to_string() } else { format!("{} encontrad{}", self.items.len(), if self.items.len() == 1 { "o" } else { "os" }) };
        text_at(&cr, &sub, &font, PAD + 40.0, 37.0, 12.0, p.subtext, 1.0, false, Anchor::Left, false);
        // interruptor
        rrect(&cr, W - PAD - 64.0, 17.0, 52.0, 28.0, 14.0);
        col(if self.powered { p.primary } else { p.surface_hi });
        let _ = cr.fill();
        cr.arc(if self.powered { W - PAD - 26.0 } else { W - PAD - 50.0 }, 31.0, 10.0, 0.0, std::f64::consts::TAU);
        col(if self.powered { p.on_primary } else { p.subtext });
        let _ = cr.fill();
        // procurar de novo
        if self.powered {
            let hot = self.hover == Some(Hit::Scan);
            text_at(&cr, "󰑐", ICONS, W - PAD - 92.0, 17.0, 22.0, if self.scanning || hot { p.primary } else { p.subtext }, 1.0, false, Anchor::Center, false);
        }
        // lista
        if !self.powered || self.items.is_empty() {
            let msg = if !self.powered { "Ligue para ver os dispositivos" } else if self.scanning { "Procurando…" } else { "Nada por perto" };
            text_at(&cr, msg, &font, W / 2.0, HEAD_H + 2.0 * ROW_H, 14.0, p.subtext, 1.0, false, Anchor::Center, false);
        }
        for i in self.scroll..(self.scroll + ROWS).min(self.items.len()) {
            let it = &self.items[i];
            let y = self.row_y(i);
            let selected = i == self.sel;
            let hot = matches!(self.hover, Some(Hit::Row(j) | Hit::Forget(j)) if j == i);
            rrect(&cr, PAD, y + 2.0, W - 2.0 * PAD, ROW_H - 6.0, 14.0);
            col(if it.active { p.primary } else if selected || hot { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            let (fg, fg2) = if it.active { (p.on_primary, p.on_primary) } else { (p.text, p.subtext) };
            text_at(&cr, &it.icon, ICONS, PAD + 14.0, y + 12.0, 22.0, fg, 1.0, false, Anchor::Left, false);
            cr.save().ok();
            cr.rectangle(PAD + 50.0, y, W - 2.0 * PAD - 100.0, ROW_H);
            cr.clip();
            text_at(&cr, &it.name, &font, PAD + 50.0, y + 8.0, 14.0, fg, 1.0, true, Anchor::Left, false);
            text_at(&cr, &it.sub, &font, PAD + 50.0, y + 28.0, 11.0, fg2, 0.9, false, Anchor::Left, false);
            cr.restore().ok();
            if it.secure && !it.known {
                text_at(&cr, "󰌾", ICONS, W - PAD - 14.0, y + 14.0, 16.0, fg2, 0.8, false, Anchor::Right, false);
            }
            if it.known {
                let fh = self.hover == Some(Hit::Forget(i));
                text_at(&cr, "󰆴", ICONS, W - PAD - 14.0, y + 14.0, 16.0, if fh { p.surface_hi } else { fg2 }, if fh { 1.0 } else { 0.7 }, false, Anchor::Right, false);
            }
            // campo de senha logo abaixo da linha
            if self.pw_row == Some(i) {
                rrect(&cr, PAD, y + ROW_H - 4.0, W - 2.0 * PAD, 40.0, 12.0);
                col(p.surface_hi);
                let _ = cr.fill();
                let dots = "●".repeat(self.pw.chars().count().min(28));
                let t = if dots.is_empty() { "Senha de ".to_string() + &it.name + "…" } else { dots };
                text_at(&cr, &t, &font, PAD + 14.0, y + ROW_H + 6.0, 14.0, if self.pw.is_empty() { p.subtext } else { p.text }, 1.0, false, Anchor::Left, false);
                text_at(&cr, "Enter conecta · Esc cancela", &font, W - PAD - 10.0, y + ROW_H + 8.0, 10.0, p.subtext, 0.8, false, Anchor::Right, false);
            }
        }
        // rodapé: status
        if let Some((s, t)) = &self.status {
            if t.elapsed() < Duration::from_secs(6) {
                text_at(&cr, s, &font, W / 2.0, self.h - FOOT_H + 8.0, 12.0, p.subtext, 1.0, false, Anchor::Center, false);
            }
        }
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
            for i in 0..n {
                buf.extend_from_slice(&data[(y + i) * stride..(y + i) * stride + row]);
            }
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.win, self.gc, W as u16, n as u16, 0, y as i16, 0, depth, &buf)?;
            y += n;
        }
        self.conn.flush()?;
        self.dirty = false;
        Ok(())
    }
}

/// Registro curto de por que o painel fechou (~/.cache/bspwm-serp/net.log).
fn log(msg: &str) {
    let p = crate::paths::cache_dir().join("net.log");
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    if std::fs::metadata(&p).map(|m| m.len() > 32_768).unwrap_or(false) {
        let _ = std::fs::remove_file(&p);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{} {msg}", crate::lockui::strftime("%T"));
    }
}

fn pid_file(kind: Kind) -> std::path::PathBuf {
    let n = if kind == Kind::Wifi { "wifi" } else { "bt" };
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join(format!("serp-net-{n}.pid"))
}

/// Abre o seletor; se já estiver aberto, fecha (o mesmo clique abre e fecha).
pub fn run(kind: Kind) -> Result<()> {
    let s = Settings::load()?;
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    // só um seletor por vez: se o outro estiver aberto, fecha ele
    for k in [Kind::Wifi, Kind::Bt] {
        if let Some(pid) = std::fs::read_to_string(pid_file(k)).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
            if std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false) && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("net")).unwrap_or(false) && pid != std::process::id() as i32 {
                log(&format!("outra chamada ({kind:?}) fechou o painel {k:?} pid {pid}"));
                unsafe {
                    libc::kill(pid, libc::SIGTERM);
                }
                if k == kind {
                    return Ok(());
                }
            }
        }
    }
    std::fs::write(pid_file(kind), std::process::id().to_string())?;
    log(&format!("abriu {kind:?}"));
    std::panic::set_hook(Box::new(|i| log(&format!("PÂNICO: {i}"))));
    let r = run_inner(&s, kind);
    log("saiu do laço");
    if let Err(e) = &r {
        log(&format!("erro: {e:#}"));
    }
    let _ = std::fs::remove_file(pid_file(kind));
    r
}

fn run_inner(s: &Settings, kind: Kind) -> Result<()> {
    let (conn, sn) = RustConnection::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let (mut mx, mut my, mut mw, mut mh) = (0i32, 0i32, screen.width_in_pixels as i32, screen.height_in_pixels as i32);
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            if let Some(m) = r.monitors.iter().find(|m| m.primary).or(r.monitors.first()) {
                (mx, my, mw, mh) = (m.x as i32, m.y as i32, m.width as i32, m.height as i32);
            }
        }
    }
    let h = HEAD_H + ROWS as f64 * ROW_H + FOOT_H + 4.0 + 44.0; // folga para o campo de senha
    // perto da barra: ao lado dela (esquerda/direita) ou embaixo/em cima (horizontal)
    let off = (s.bar.width + s.bar.margin) as i32 + 10;
    let (px, py) = match s.bar.position.as_str() {
        "left" => (mx + off, my + 16),
        "right" => (mx + mw - W as i32 - off, my + 16),
        "bottom" => (mx + mw - W as i32 - 14, my + mh - h as i32 - off),
        _ => (mx + mw - W as i32 - 14, my + off),
    };

    let (pal_map, _) = palette::resolve(s)?;
    let pal = Pal {
        bg: rgb(&pal_map, "bg", "#181825"),
        surface: rgb(&pal_map, "surface", "#313244"),
        surface_hi: rgb(&pal_map, "surface_hi", "#45475a"),
        text: rgb(&pal_map, "text", "#cdd6f4"),
        subtext: rgb(&pal_map, "subtext", "#a6adc8"),
        primary: rgb(&pal_map, "primary", "#cba6f7"),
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
        h as u16,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
    )?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-net\0SerpNet\0")?;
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

    let (tx, rx) = channel::<Ev>();
    let mut app = App {
        conn,
        win,
        gc,
        h,
        frame: ImageSurface::create(Format::Rgb24, W as i32, h as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        kind,
        items: vec![],
        powered: true,
        scanning: false,
        status: None,
        sel: 0,
        scroll: 0,
        pw_row: None,
        pw: String::new(),
        tx: tx.clone(),
        rx,
        xstate,
        hover: None,
        quit: false,
        dirty: true,
    };
    // leitura inicial e periódica em segundo plano + busca ao abrir
    let t2 = tx.clone();
    std::thread::spawn(move || {
        loop {
            let (items, on) = read(kind);
            if t2.send(Ev::List(items, on)).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2500));
        }
    });
    start_scan(kind, &tx);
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
                    if x < 0.0 || y < 0.0 || x > W || y > h {
                        log(&format!("fechou: clique fora em {x},{y} (janela {W}x{h})"));
                        app.quit = true;
                        continue;
                    }
                    match e.detail {
                        1 => match app.hit(x, y) {
                            Some(Hit::Power) => app.toggle_power(),
                            Some(Hit::Scan) => {
                                start_scan(kind, &tx);
                                app.say("Procurando…");
                            }
                            Some(Hit::Row(i)) => app.activate(i),
                            Some(Hit::Forget(i)) => app.forget(i),
                            None => {}
                        },
                        4 => {
                            app.scroll = app.scroll.saturating_sub(1);
                            app.dirty = true;
                        }
                        5 => {
                            app.scroll = (app.scroll + 1).min(app.items.len().saturating_sub(ROWS));
                            app.dirty = true;
                        }
                        _ => {}
                    }
                }
                Event::MotionNotify(e) => {
                    if moved.elapsed() > Duration::from_millis(16) {
                        moved = Instant::now();
                        let hv = app.hit(e.event_x as f64, e.event_y as f64);
                        if hv != app.hover {
                            if let Some(Hit::Row(i) | Hit::Forget(i)) = hv {
                                app.sel = i;
                            }
                            app.hover = hv;
                            app.dirty = true;
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        while let Ok(ev) = app.rx.try_recv() {
            match ev {
                Ev::List(items, on) => {
                    app.items = items;
                    app.powered = on;
                    app.sel = app.sel.min(app.items.len().saturating_sub(1));
                    app.scroll = app.scroll.min(app.items.len().saturating_sub(ROWS));
                    app.dirty = true;
                }
                Ev::Status(t) => app.say(t),
                Ev::Scanning(b) => {
                    app.scanning = b;
                    app.dirty = true;
                }
            }
        }
        if app.status.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(6) && t.elapsed() < Duration::from_millis(6100)) {
            app.dirty = true;
        }
        if app.dirty {
            app.fit()?;
            app.draw();
            app.present()?;
        }
        std::thread::sleep(Duration::from_millis(10));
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
    fn redes_wifi_sem_repetir_e_na_ordem() {
        let list = "*:UMC:82:WPA2\n :UMC:60:WPA2\n :Cafe:45:WPA2\n :Aberta:30:--\n ::50:WPA2\n :Casa\\: 5G:90:WPA2 WPA3\n";
        let saved = "UMC:802-11-wireless\nCasa\\: 5G:802-11-wireless\nVPN:vpn\n";
        let v = parse_wifi(list, saved);
        let names: Vec<&str> = v.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["UMC", "Casa: 5G", "Cafe", "Aberta"], "ativa primeiro, depois as salvas, depois por sinal; sem repetir nem SSID vazio");
        assert!(v[0].active && v[0].known && v[0].secure);
        assert!(!v[3].secure && v[3].sub.starts_with("aberta"));
        assert!(v[2].secure && !v[2].known);
    }

    #[test]
    fn dispositivos_bluetooth() {
        let info = "Device AA:BB\n\tName: Fone\n\tPaired: yes\n\tTrusted: yes\n\tConnected: yes\n\tIcon: audio-headset\n\tBattery Percentage: 0x50 (80)\n";
        let (p, c, icon, bat) = parse_bt_info(info);
        assert!(p && c && icon == "audio-headset" && bat == Some(80));
        assert_eq!(bt_icon(&icon), "󰋋");
        let (p2, c2, _, b2) = parse_bt_info("Device X\n\tPaired: no\n\tConnected: no\n");
        assert!(!p2 && !c2 && b2.is_none());
        assert_eq!(signal_icon(5), "󰤯");
        assert_eq!(signal_icon(100), "󰤨");
    }
}
