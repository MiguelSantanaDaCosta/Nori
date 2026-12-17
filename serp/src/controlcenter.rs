// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Central de controle (Super+C): painel no canto superior direito com mídia (capa), atalhos (Wi-Fi, Bluetooth, não perturbe,
//! caffeine, luz noturna, perfil de energia), volume geral, brilho e volume por aplicativo.
//!
//! Mouse: clique nos cartões, arraste os controles, role sobre eles para ajustar. Esc ou clicar fora fecha.
//! O estado é lido em segundo plano (nmcli, bluetoothctl, wpctl, pactl, playerctl, brightnessctl...), então abrir nunca trava.
use crate::lockui::{Anchor, Rgb, rrect, text_at};
use crate::{config::Settings, palette, paths};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const W: f64 = 400.0;
const PAD: f64 = 18.0;
const MEDIA_H: f64 = 104.0;
const HEAD_H: f64 = 74.0;
const NOTIF_H: f64 = 54.0;
const TILE_H: f64 = 62.0;
const GAP: f64 = 10.0;
const ICONS: &str = "Symbols Nerd Font Mono";

#[derive(Clone, Default, Debug, PartialEq)]
pub struct AppVol {
    pub id: u32,
    pub name: String,
    pub vol: f64,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Notif {
    pub id: i64,
    pub app: String,
    pub summary: String,
    pub body: String,
    pub critical: bool,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Media {
    pub status: String,
    pub artist: String,
    pub title: String,
    pub cover: Option<std::path::PathBuf>,
}

#[derive(Clone, Default, Debug)]
pub struct St {
    pub wifi: bool,
    pub ssid: String,
    pub bt: bool,
    pub bt_dev: String,
    pub dnd: bool,
    pub caf: bool,
    pub night: bool,
    /// troca manual em vigor (contra a agenda): botão direito no cartão volta ao automático
    pub night_manual: Option<bool>,
    pub prof: String,
    pub profs: Vec<String>,
    pub vol: f64,
    pub mute: bool,
    pub bright: Option<f64>,
    pub apps: Vec<AppVol>,
    pub media: Option<Media>,
    pub notifs: Vec<Notif>,
}

// ───────────────────────── leitura do estado ─────────────────────────
fn out(prog: &str, args: &[&str]) -> String {
    Command::new(prog).args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

/// "Volume: 0.50 [MUTED]" -> (0.5, true)
pub fn parse_wpctl(s: &str) -> Option<(f64, bool)> {
    let v = s.split_whitespace().nth(1)?.parse::<f64>().ok()?;
    Some((v, s.contains("MUTED")))
}

/// `dunstctl history` -> notificações, as mais novas primeiro (id maior = mais nova).
pub fn parse_history(json: &str) -> Vec<Notif> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    let mut r: Vec<Notif> = v["data"][0]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|n| {
            let g = |k: &str| n[k]["data"].as_str().unwrap_or("").replace('\n', " ");
            Notif { id: n["id"]["data"].as_i64().unwrap_or(0), app: g("appname"), summary: g("summary"), body: g("body"), critical: g("urgency").eq_ignore_ascii_case("CRITICAL") }
        })
        .collect();
    r.sort_by_key(|n| std::cmp::Reverse(n.id));
    r.truncate(20);
    r
}

/// Saída de `brightnessctl -m` ("disp,backlight,32765,50%,65535") -> 0.5
pub fn parse_brightness(s: &str) -> Option<f64> {
    let p = s.lines().next()?.split(',').nth(3)?.trim().trim_end_matches('%');
    Some(p.parse::<f64>().ok()? / 100.0)
}

/// `pactl -f json list sink-inputs` -> apps com volume
pub fn parse_sink_inputs(json: &str) -> Vec<AppVol> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    let mut r = vec![];
    for it in v.as_array().cloned().unwrap_or_default() {
        let id = it["index"].as_u64().unwrap_or(0) as u32;
        let props = &it["properties"];
        let name = props["application.name"].as_str().or_else(|| props["media.name"].as_str()).unwrap_or("Aplicativo").to_string();
        let vol = it["volume"].as_object().and_then(|m| m.values().next()).and_then(|c| c["value"].as_f64()).map(|x| x / 65536.0).unwrap_or(0.0);
        if !r.iter().any(|a: &AppVol| a.name == name) {
            r.push(AppVol { id, name, vol });
        }
    }
    r
}

pub(crate) fn cover_path(url: &str) -> Option<std::path::PathBuf> {
    if let Some(p) = url.strip_prefix("file://") {
        return Some(std::path::PathBuf::from(p));
    }
    if url.starts_with("http") {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        url.hash(&mut h);
        let p = paths::cache_dir().join(format!("cover-{:x}", h.finish()));
        if !p.exists() {
            let _ = std::fs::create_dir_all(paths::cache_dir());
            let _ = Command::new("curl").args(["-sL", "-m", "4", "-o"]).arg(&p).arg(url).stderr(Stdio::null()).status();
        }
        return p.exists().then_some(p);
    }
    None
}

/// Dados de exemplo para capturas de tela e documentação (NORI_DEMO=1): nada do seu sistema aparece.
fn demo_state() -> St {
    St {
        wifi: true,
        ssid: "Casa 5G".into(),
        bt: true,
        bt_dev: "Fones Nori".into(),
        dnd: false,
        caf: false,
        night: false,
        night_manual: None,
        prof: "balanced".into(),
        profs: ["power-saver", "balanced", "performance"].map(String::from).to_vec(),
        vol: 0.64,
        mute: false,
        bright: Some(0.7),
        apps: vec![AppVol { id: 1, name: "Spotify".into(), vol: 0.8 }, AppVol { id: 2, name: "Firefox".into(), vol: 0.45 }],
        media: Some(Media { status: "Playing".into(), artist: "Nirvana".into(), title: "Something in the Way".into(), cover: std::env::var("NORI_DEMO_COVER").ok().map(std::path::PathBuf::from) }),
        notifs: vec![
            Notif { id: 3, app: "Mensagens".into(), summary: "Ana".into(), body: "Vamos almoçar hoje?".into(), critical: false },
            Notif { id: 2, app: "Spotify".into(), summary: "Something in the Way".into(), body: "Nirvana — Nevermind".into(), critical: false },
            Notif { id: 1, app: "Bateria".into(), summary: "Bateria baixa".into(), body: "Conecte o carregador".into(), critical: true },
        ],
    }
}

pub fn read_state() -> St {
    if std::env::var_os("NORI_DEMO").is_some() {
        return demo_state();
    }
    let mut s = St { wifi: out("nmcli", &["radio", "wifi"]).trim() == "enabled", ..Default::default() };
    if s.wifi {
        s.ssid = out("nmcli", &["-t", "-f", "active,ssid", "dev", "wifi"]).lines().find_map(|l| l.strip_prefix("yes:")).unwrap_or("").to_string();
    }
    s.bt = out("bluetoothctl", &["show"]).contains("Powered: yes");
    if s.bt {
        s.bt_dev = out("bluetoothctl", &["devices", "Connected"]).lines().next().map(|l| l.splitn(3, ' ').nth(2).unwrap_or("").to_string()).unwrap_or_default();
    }
    s.dnd = out("dunstctl", &["is-paused"]).trim() == "true";
    s.notifs = parse_history(&out("dunstctl", &["history"]));
    s.caf = crate::notif::caffeine_on();
    let cfg = Settings::load().unwrap_or_default();
    s.night = crate::night::is_on(&cfg);
    s.night_manual = crate::night::manual();
    s.prof = out("powerprofilesctl", &["get"]).trim().to_string();
    let l = out("powerprofilesctl", &["list"]);
    s.profs = ["power-saver", "balanced", "performance"].iter().filter(|p| l.contains(&format!("{p}:"))).map(|p| p.to_string()).collect();
    if let Some((v, m)) = parse_wpctl(&out("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])) {
        s.vol = v;
        s.mute = m;
    }
    s.bright = parse_brightness(&out("brightnessctl", &["-m"]));
    s.apps = parse_sink_inputs(&out("pactl", &["-f", "json", "list", "sink-inputs"]));
    let m = out("playerctl", &["metadata", "--format", "{{status}}\u{1f}{{artist}}\u{1f}{{title}}\u{1f}{{mpris:artUrl}}"]);
    let mut p = m.trim_end().split('\u{1f}');
    let (st, ar, ti, art) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
    if (st == "Playing" || st == "Paused") && !ti.is_empty() {
        s.media = Some(Media { status: st.into(), artist: ar.into(), title: ti.into(), cover: cover_path(art) });
    }
    s
}

pub fn next_profile(cur: &str, profs: &[String]) -> Option<String> {
    if profs.is_empty() {
        return None;
    }
    let i = profs.iter().position(|p| p == cur).map(|i| i + 1).unwrap_or(0);
    Some(profs[i % profs.len()].clone())
}

pub fn profile_label(p: &str) -> &str {
    match p {
        "power-saver" => "Economia",
        "balanced" => "Equilibrado",
        "performance" => "Desempenho",
        o => o,
    }
}

// ───────────────────────── janela ─────────────────────────
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sl {
    Master,
    Bright,
    App(usize),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Tile(usize),
    Slider(Sl),
    Mute,
    Prev,
    Play,
    Next,
    NotifRm(usize),
    NotifClear,
    MediaOpen,
}

struct Lay {
    notif_head: f64,
    notif_rows: Vec<f64>,
    tiles: Vec<(f64, f64, f64, f64)>,
    sliders: Vec<(Sl, f64, f64)>, // (qual, y, altura)
    apps_header: Option<f64>,
    /// y onde começa a região rolável (apps e notificações); acima dela tudo é fixo (energia, rede, volume geral, brilho)
    var_top: f64,
    h: f64,
}

const TRACK_X0: f64 = PAD + 44.0;
const TRACK_X1: f64 = W - PAD - 52.0;

/// Altura que a janela pode ter na área útil de um monitor: desconta o que a barra reserva e as margens.
/// Devolve (y inicial, altura máxima). `bar_top`/`bar_bottom` = espaço reservado pela barra em cima/embaixo.
pub fn usable_height(mon_y: i32, mon_h: i32, bar_top: i32, bar_bottom: i32) -> (i32, i32) {
    let top = mon_y + bar_top.max(14);
    let bottom = mon_y + mon_h - bar_bottom.max(14);
    (top, (bottom - top).max(200))
}

/// Coordenada da janela -> coordenada do conteúdo (a região rolável é desenhada deslocada).
fn content_y(y: f64, var_top: f64, scroll: f64) -> f64 {
    if y >= var_top { y + scroll } else { y }
}

fn lay(st: &St, slots: usize, nslots: usize) -> Lay {
    let mut y = PAD + HEAD_H + MEDIA_H + 12.0;
    let tw = (W - 2.0 * PAD - GAP) / 2.0;
    let mut tiles = vec![];
    for i in 0..6 {
        tiles.push((PAD + (i % 2) as f64 * (tw + GAP), y + (i / 2) as f64 * (TILE_H + GAP), tw, TILE_H));
    }
    y += 3.0 * TILE_H + 2.0 * GAP + 16.0;
    let mut sliders = vec![(Sl::Master, y, 40.0)];
    y += 44.0;
    if st.bright.is_some() {
        sliders.push((Sl::Bright, y, 40.0));
        y += 44.0;
    }
    let var_top = y;
    let mut apps_header = None;
    let n = st.apps.len().min(slots);
    if n > 0 {
        apps_header = Some(y + 4.0);
        y += 28.0;
        for i in 0..n {
            sliders.push((Sl::App(i), y, 50.0));
            y += 52.0;
        }
    }
    // notificações: cabeçalho + até `nslots` linhas (sempre ao menos uma, com "tudo em dia" quando vazio)
    y += 8.0;
    let notif_head = y + 4.0;
    y += 30.0;
    let mut notif_rows = vec![];
    for _ in 0..nslots.max(1) {
        notif_rows.push(y);
        y += NOTIF_H + 6.0;
    }
    let _ = st;
    Lay { notif_head, notif_rows, tiles, sliders, apps_header, var_top, h: y + PAD - 12.0 }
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

struct App {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    h: f64,
    frame: ImageSurface,
    pal: Pal,
    font: String,
    st: St,
    slots: usize,
    nslots: usize,
    /// deslocamento da região rolável (px)
    scroll: f64,
    nori: Option<ImageSurface>,
    nori_file: String,
    rx: Receiver<St>,
    tx: Sender<St>,
    cover: Option<(std::path::PathBuf, Option<ImageSurface>)>,
    drag: Option<Sl>,
    last_send: Instant,
    hover: Option<Hit>,
    quit: bool,
    dirty: bool,
}

/// Roda um comando sem travar a tela e, depois, relê o estado.
fn act(tx: &Sender<St>, prog: &str, args: Vec<String>, refresh: bool) {
    let (tx, prog) = (tx.clone(), prog.to_string());
    std::thread::spawn(move || {
        let _ = Command::new(&prog).args(&args).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if refresh {
            std::thread::sleep(Duration::from_millis(450));
            let _ = tx.send(read_state());
        }
    });
}

impl App {
    fn lay(&self) -> Lay {
        lay(&self.st, self.st.apps.len().min(5), self.st.notifs.len().clamp(1, 4))
    }

    fn max_scroll(&self) -> f64 {
        (self.lay().h - self.h).max(0.0)
    }

    fn scroll_by(&mut self, dy: f64) {
        let m = self.max_scroll();
        let n = (self.scroll + dy).clamp(0.0, m);
        if (n - self.scroll).abs() > 0.1 {
            self.scroll = n;
            self.dirty = true;
        }
    }

    fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        let l = self.lay();
        // a região rolável é desenhada deslocada: o clique usa a mesma coordenada do desenho
        let y = content_y(y, l.var_top, self.scroll.min(self.max_scroll()));
        // mídia: botões
        let ym = y - HEAD_H;
        if (PAD..=W - PAD).contains(&x) && (PAD..=PAD + MEDIA_H).contains(&ym) {
            let y = ym;
            let by = PAD + MEDIA_H - 40.0;
            if y >= by && x > PAD + MEDIA_H + 10.0 {
                let bx = PAD + MEDIA_H + 10.0;
                return match ((x - bx) / 44.0) as i32 {
                    0 => Some(Hit::Prev),
                    1 => Some(Hit::Play),
                    2 => Some(Hit::Next),
                    _ => None,
                };
            }
            return Some(Hit::MediaOpen);
        }
        if y >= l.notif_head - 4.0 && y <= l.notif_head + 22.0 && x > W - PAD - 90.0 && !self.st.notifs.is_empty() {
            return Some(Hit::NotifClear);
        }
        for (i, ry) in l.notif_rows.iter().enumerate() {
            if y >= *ry && y <= ry + NOTIF_H && x >= PAD && x <= W - PAD && i < self.st.notifs.len() {
                return Some(Hit::NotifRm(i));
            }
        }
        for (i, t) in l.tiles.iter().enumerate() {
            if x >= t.0 && x <= t.0 + t.2 && y >= t.1 && y <= t.1 + t.3 {
                return Some(Hit::Tile(i));
            }
        }
        for (s, sy, sh) in &l.sliders {
            if y >= *sy && y <= sy + sh {
                if *s == Sl::Master && x < TRACK_X0 - 6.0 {
                    return Some(Hit::Mute);
                }
                if x >= TRACK_X0 - 10.0 && x <= TRACK_X1 + 10.0 {
                    return Some(Hit::Slider(*s));
                }
            }
        }
        None
    }

    fn slider_value(&self, s: Sl) -> f64 {
        match s {
            Sl::Master => self.st.vol,
            Sl::Bright => self.st.bright.unwrap_or(0.0),
            Sl::App(i) => self.st.apps.get(i).map(|a| a.vol).unwrap_or(0.0),
        }
    }

    fn set_slider(&mut self, s: Sl, v: f64, finish: bool) {
        let v = v.clamp(0.0, 1.0);
        match s {
            Sl::Master => {
                self.st.vol = v;
                act(&self.tx, "wpctl", vec!["set-volume".into(), "@DEFAULT_AUDIO_SINK@".into(), format!("{v:.2}")], finish);
            }
            Sl::Bright => {
                self.st.bright = Some(v);
                act(&self.tx, "brightnessctl", vec!["-q".into(), "set".into(), format!("{}%", (v * 100.0).round().max(1.0))], finish);
            }
            Sl::App(i) => {
                if let Some(a) = self.st.apps.get_mut(i) {
                    a.vol = v;
                    let id = a.id.to_string();
                    act(&self.tx, "pactl", vec!["set-sink-input-volume".into(), id, format!("{}%", (v * 100.0).round())], finish);
                }
            }
        }
        self.dirty = true;
    }

    fn drag_to(&mut self, s: Sl, x: f64, finish: bool) {
        if !finish && self.last_send.elapsed() < Duration::from_millis(45) {
            // só atualiza o desenho; o comando sai no próximo intervalo
            let v = ((x - TRACK_X0) / (TRACK_X1 - TRACK_X0)).clamp(0.0, 1.0);
            match s {
                Sl::Master => self.st.vol = v,
                Sl::Bright => self.st.bright = Some(v),
                Sl::App(i) => {
                    if let Some(a) = self.st.apps.get_mut(i) {
                        a.vol = v
                    }
                }
            }
            self.dirty = true;
            return;
        }
        self.last_send = Instant::now();
        self.set_slider(s, (x - TRACK_X0) / (TRACK_X1 - TRACK_X0), finish);
    }

    fn click(&mut self, h: Hit, x: f64) {
        let me = "/proc/self/exe";
        match h {
            Hit::Tile(i) if i < 2 && x > self.lay().tiles[i].0 + self.lay().tiles[i].2 - 38.0 => {
                // o "›" do cartão abre o seletor
                let _ = Command::new("/proc/self/exe").args(["net", if i == 0 { "wifi" } else { "bt" }]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                self.quit = true;
            }
            Hit::Tile(i) => {
                match i {
                    0 => {
                        self.st.wifi = !self.st.wifi;
                        act(&self.tx, "nmcli", vec!["radio".into(), "wifi".into(), if self.st.wifi { "on" } else { "off" }.into()], true);
                    }
                    1 => {
                        self.st.bt = !self.st.bt;
                        act(&self.tx, "bluetoothctl", vec!["power".into(), if self.st.bt { "on" } else { "off" }.into()], true);
                    }
                    2 => {
                        self.st.dnd = !self.st.dnd;
                        act(&self.tx, "dunstctl", vec!["set-paused".into(), "toggle".into()], true);
                    }
                    3 => {
                        self.st.caf = !self.st.caf;
                        act(&self.tx, me, vec!["caffeine".into(), "toggle".into()], true);
                    }
                    4 => {
                        self.st.night = !self.st.night;
                        act(&self.tx, me, vec!["night".into(), "toggle".into()], true);
                    }
                    _ => {
                        if let Some(n) = next_profile(&self.st.prof, &self.st.profs) {
                            self.st.prof = n.clone();
                            act(&self.tx, "powerprofilesctl", vec!["set".into(), n], true);
                        }
                    }
                }
                self.dirty = true;
            }
            Hit::Slider(s) => {
                self.drag = Some(s);
                self.last_send = Instant::now() - Duration::from_secs(1);
                self.drag_to(s, x, false);
            }
            Hit::Mute => {
                self.st.mute = !self.st.mute;
                act(&self.tx, "wpctl", vec!["set-mute".into(), "@DEFAULT_AUDIO_SINK@".into(), "toggle".into()], true);
                self.dirty = true;
            }
            Hit::NotifRm(i) => {
                if let Some(n) = self.st.notifs.get(i) {
                    act(&self.tx, "dunstctl", vec!["history-rm".into(), n.id.to_string()], true);
                    self.st.notifs.remove(i);
                    self.dirty = true;
                }
            }
            Hit::MediaOpen => {
                let _ = Command::new("/proc/self/exe").arg("media").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                self.quit = true;
            }
            Hit::NotifClear => {
                self.st.notifs.clear();
                act(&self.tx, "dunstctl", vec!["history-clear".into()], true);
                self.dirty = true;
            }
            Hit::Prev => act(&self.tx, "playerctl", vec!["previous".into()], true),
            Hit::Next => act(&self.tx, "playerctl", vec!["next".into()], true),
            Hit::Play => act(&self.tx, "playerctl", vec!["play-pause".into()], true),
        }
    }

    fn load_cover(&mut self) {
        let want = self.st.media.as_ref().and_then(|m| m.cover.clone());
        match (&self.cover, want) {
            (Some((p, _)), Some(w)) if *p == w => {}
            (_, Some(w)) => {
                let surf = image::open(&w).ok().and_then(|i| crate::clippick::bgra(&i.thumbnail(160, 160).to_rgba8()));
                self.cover = Some((w, surf));
            }
            (_, None) => self.cover = None,
        }
    }

    fn load_nori(&mut self) {
        // humor: dorme com o não perturbe, brava se há crítica, senão normal
        let f = if self.st.dnd { "nori-sono.png" } else if self.st.notifs.iter().any(|n| n.critical) { "nori-brava.png" } else { "nori.png" };
        if self.nori_file != f {
            self.nori_file = f.to_string();
            self.nori = image::open(paths::root().join("generated").join(f)).ok().and_then(|i| crate::clippick::bgra(&i.to_rgba8()));
        }
    }

    fn draw(&mut self) {
        self.load_cover();
        self.load_nori();
        let l = self.lay();
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        let font = self.font.clone();
        let col = |c: Rgb| cr.set_source_rgb(c[0], c[1], c[2]);
        col(p.bg);
        let _ = cr.paint();
        // ── cabeçalho: a Nori (com humor), saudação e data
        {
            let hour: i32 = crate::lockui::strftime("%H").parse().unwrap_or(12);
            let greet = if hour < 5 { "Boa madrugada" } else if hour < 12 { "Bom dia" } else if hour < 18 { "Boa tarde" } else { "Boa noite" };
            let user = std::env::var("USER").unwrap_or_default();
            if let Some(img) = &self.nori {
                cr.save().ok();
                cr.arc(PAD + 30.0, PAD + 30.0, 30.0, 0.0, std::f64::consts::TAU);
                cr.clip();
                cr.translate(PAD, PAD);
                let k = 60.0 / img.width().max(1) as f64;
                cr.scale(k, k);
                let _ = cr.set_source_surface(img, 0.0, 0.0);
                let _ = cr.paint();
                cr.restore().ok();
            }
            text_at(&cr, &format!("{greet}, {user}"), &font, PAD + 74.0, PAD + 6.0, 18.0, p.text, 1.0, true, Anchor::Left, false);
            let date = crate::lockui::date_text();
            text_at(&cr, &date, &font, PAD + 74.0, PAD + 32.0, 13.0, p.subtext, 1.0, false, Anchor::Left, false);
        }
        // ── mídia
        cr.save().ok();
        cr.translate(0.0, HEAD_H);
        rrect(&cr, PAD, PAD, W - 2.0 * PAD, MEDIA_H, 18.0);
        col(p.surface);
        let _ = cr.fill();
        let cs = MEDIA_H - 16.0;
        let (cx, cy) = (PAD + 8.0, PAD + 8.0);
        rrect(&cr, cx, cy, cs, cs, 12.0);
        match &self.cover {
            Some((_, Some(img))) => {
                cr.save().ok();
                cr.clip();
                cr.translate(cx, cy);
                let k = cs / img.width().max(1) as f64;
                cr.scale(k, k);
                let _ = cr.set_source_surface(img, 0.0, 0.0);
                let _ = cr.paint();
                cr.restore().ok();
            }
            _ => {
                col(p.surface_hi);
                let _ = cr.fill();
                text_at(&cr, "󰎇", ICONS, cx + cs / 2.0, cy + cs / 2.0 - 16.0, 32.0, p.subtext, 1.0, false, Anchor::Center, false);
            }
        }
        let tx0 = PAD + MEDIA_H + 10.0;
        let tw = W - PAD - tx0 - 10.0;
        let clip_text = |cr: &Context, t: &str, y: f64, px: f64, c: Rgb, bold: bool| {
            cr.save().ok();
            cr.rectangle(tx0, y - 2.0, tw, px + 8.0);
            cr.clip();
            text_at(cr, t, &font, tx0, y, px, c, 1.0, bold, Anchor::Left, false);
            cr.restore().ok();
        };
        match &self.st.media {
            Some(m) => {
                clip_text(&cr, &m.title, PAD + 12.0, 16.0, p.text, true);
                clip_text(&cr, if m.artist.is_empty() { "—" } else { &m.artist }, PAD + 36.0, 13.0, p.subtext, false);
                for (i, ic) in ["󰒮", if m.status == "Playing" { "󰏤" } else { "󰐊" }, "󰒭"].iter().enumerate() {
                    let hot = self.hover == Some([Hit::Prev, Hit::Play, Hit::Next][i]);
                    let bx = tx0 + i as f64 * 44.0;
                    if hot {
                        rrect(&cr, bx, PAD + MEDIA_H - 44.0, 40.0, 36.0, 18.0);
                        col(p.surface_hi);
                        let _ = cr.fill();
                    }
                    text_at(&cr, ic, ICONS, bx + 20.0, PAD + MEDIA_H - 42.0, 22.0, if i == 1 { p.primary } else { p.text }, 1.0, false, Anchor::Center, false);
                }
            }
            None => {
                clip_text(&cr, "Nada tocando", PAD + 14.0, 16.0, p.text, true);
                clip_text(&cr, "Abra um player para controlar aqui", PAD + 38.0, 12.0, p.subtext, false);
            }
        }
        cr.restore().ok();
        // ── atalhos
        let st = &self.st;
        let prof = profile_label(&st.prof).to_string();
        let tiles: [(&str, &str, String, bool); 6] = [
            ("󰖩", "Wi-Fi", if !st.wifi { "Desligado".into() } else if st.ssid.is_empty() { "Ligado".into() } else { st.ssid.clone() }, st.wifi),
            ("󰂯", "Bluetooth", if !st.bt { "Desligado".into() } else if st.bt_dev.is_empty() { "Ligado".into() } else { st.bt_dev.clone() }, st.bt),
            ("󰂛", "Não perturbe", if st.dnd { "Ativo".into() } else { "Desligado".into() }, st.dnd),
            ("󰅶", "Caffeine", if st.caf { "Tela sempre ligada".into() } else { "Desligado".into() }, st.caf),
            ("󰖔", "Luz noturna", match (st.night, st.night_manual) { (true, Some(_)) => "Ligada · manual".into(), (false, Some(_)) => "Desligada · manual".into(), (true, None) => "Ligada".into(), (false, None) => "Desligada".into() }, st.night),
            ("󰓅", "Energia", if prof.is_empty() { "—".into() } else { prof }, !st.prof.is_empty() && st.prof != "power-saver"),
        ];
        for (i, (ic, name, sub, on)) in tiles.iter().enumerate() {
            let (x, y, w, h) = l.tiles[i];
            rrect(&cr, x, y, w, h, 18.0);
            col(if *on { p.primary } else if self.hover == Some(Hit::Tile(i)) { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            let (fg, fg2) = if *on { (p.on_primary, p.on_primary) } else { (p.text, p.subtext) };
            text_at(&cr, ic, ICONS, x + 16.0, y + h / 2.0 - 12.0, 24.0, fg, 1.0, false, Anchor::Left, false);
            cr.save().ok();
            cr.rectangle(x + 52.0, y, w - 60.0, h);
            cr.clip();
            text_at(&cr, name, &font, x + 52.0, y + 12.0, 14.0, fg, 1.0, true, Anchor::Left, false);
            if i < 2 {
                text_at(&cr, "󰅂", ICONS, x + w - 14.0, y + h / 2.0 - 10.0, 20.0, fg2, 0.85, false, Anchor::Right, false);
            }
            text_at(&cr, sub, &font, x + 52.0, y + 33.0, 12.0, fg2, 0.9, false, Anchor::Left, false);
            cr.restore().ok();
        }
        // ── controles
        let slider = |cr: &Context, s: Sl, y: f64, h: f64, icon: &str, label: Option<&str>, v: f64, dim: bool| {
            let ty = if label.is_some() { y + h - 18.0 } else { y + h / 2.0 };
            let hot = self.hover == Some(Hit::Slider(s)) || self.drag == Some(s);
            if let Some(lb) = label {
                text_at(cr, lb, &font, TRACK_X0, y + 2.0, 12.0, p.subtext, 1.0, false, Anchor::Left, false);
            }
            text_at(cr, icon, ICONS, PAD + 8.0, ty - 12.0, 20.0, if dim { p.subtext } else { p.text }, 1.0, false, Anchor::Left, false);
            rrect(cr, TRACK_X0, ty - 4.0, TRACK_X1 - TRACK_X0, 8.0, 4.0);
            col(p.surface_hi);
            let _ = cr.fill();
            let fx = TRACK_X0 + (TRACK_X1 - TRACK_X0) * v.clamp(0.0, 1.0);
            if fx > TRACK_X0 + 1.0 {
                rrect(cr, TRACK_X0, ty - 4.0, fx - TRACK_X0, 8.0, 4.0);
                col(if dim { p.subtext } else { p.primary });
                let _ = cr.fill();
            }
            cr.arc(fx, ty, if hot { 9.0 } else { 7.0 }, 0.0, std::f64::consts::TAU);
            col(if dim { p.subtext } else { p.primary });
            let _ = cr.fill();
            text_at(cr, &format!("{}%", (v * 100.0).round() as i32), &font, W - PAD - 4.0, ty - 9.0, 13.0, p.text, 1.0, false, Anchor::Right, false);
        };
        for (s, y, h) in &l.sliders {
            match *s {
                Sl::Master => {
                    let ic = if st.mute || st.vol <= 0.001 { "󰝟" } else if st.vol < 0.4 { "󰕿" } else if st.vol < 0.75 { "󰖀" } else { "󰕾" };
                    slider(&cr, *s, *y, *h, ic, None, st.vol, st.mute);
                }
                Sl::Bright => slider(&cr, *s, *y, *h, "󰃠", None, st.bright.unwrap_or(0.0), false),
                Sl::App(_) => {}
            }
        }
        // ── região rolável (aplicativos e notificações): recortada abaixo da parte fixa e deslocada pela rolagem
        let scroll = self.scroll.min((l.h - self.h).max(0.0));
        cr.save().ok();
        cr.rectangle(0.0, l.var_top, W, self.h - l.var_top);
        cr.clip();
        cr.translate(0.0, -scroll);
        for (s, y, h) in &l.sliders {
            if let Sl::App(i) = *s {
                if let Some(a) = st.apps.get(i) {
                    slider(&cr, *s, *y, *h, "󰎆", Some(&a.name), a.vol, false);
                }
            }
        }
        if let Some(hy) = l.apps_header {
            text_at(&cr, "Aplicativos", &font, PAD + 4.0, hy, 12.0, p.subtext, 1.0, true, Anchor::Left, false);
        }
        // ── notificações
        let nn = self.st.notifs.len();
        text_at(&cr, &if nn > 0 { format!("Notificações · {nn}") } else { "Notificações".to_string() }, &font, PAD + 4.0, l.notif_head, 12.0, p.subtext, 1.0, true, Anchor::Left, false);
        if nn > 0 {
            let hot = self.hover == Some(Hit::NotifClear);
            text_at(&cr, "Limpar", &font, W - PAD - 4.0, l.notif_head, 12.0, if hot { p.primary } else { p.subtext }, 1.0, true, Anchor::Right, false);
        }
        if nn == 0 {
            rrect(&cr, PAD, l.notif_rows[0], W - 2.0 * PAD, NOTIF_H, 16.0);
            col(p.surface);
            let _ = cr.fill();
            text_at(&cr, "Tudo em dia ✨", &font, W / 2.0, l.notif_rows[0] + 16.0, 14.0, p.subtext, 1.0, false, Anchor::Center, false);
        }
        for (i, ry) in l.notif_rows.iter().enumerate() {
            let Some(n) = self.st.notifs.get(i) else { break };
            rrect(&cr, PAD, *ry, W - 2.0 * PAD, NOTIF_H, 16.0);
            col(if self.hover == Some(Hit::NotifRm(i)) { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            // barra de cor à esquerda: crítica em erro, as demais no tema
            rrect(&cr, PAD + 8.0, *ry + 10.0, 4.0, NOTIF_H - 20.0, 2.0);
            col(if n.critical { p.error } else { p.primary });
            let _ = cr.fill();
            cr.save().ok();
            cr.rectangle(PAD + 22.0, *ry, W - 2.0 * PAD - 34.0, NOTIF_H);
            cr.clip();
            let head = if n.app.is_empty() { n.summary.clone() } else { format!("{} · {}", n.app, n.summary) };
            text_at(&cr, &head, &font, PAD + 22.0, *ry + 8.0, 13.0, p.text, 1.0, true, Anchor::Left, false);
            text_at(&cr, if n.body.is_empty() { "(sem texto)" } else { &n.body }, &font, PAD + 22.0, *ry + 30.0, 12.0, p.subtext, 1.0, false, Anchor::Left, false);
            cr.restore().ok();
        }
        cr.restore().ok(); // fim da região rolável
        // indicador de rolagem
        let over = l.h - self.h;
        if over > 0.5 {
            let (ty, th) = (l.var_top + 4.0, self.h - l.var_top - 8.0);
            let knob = (th * (self.h - l.var_top) / (l.h - l.var_top)).max(24.0);
            let ky = ty + (th - knob) * (scroll / over);
            rrect(&cr, W - 7.0, ky, 3.0, knob, 1.5);
            cr.set_source_rgba(p.subtext[0], p.subtext[1], p.subtext[2], 0.55);
            let _ = cr.fill();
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

fn pid_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-controlcenter.pid")
}

/// Abre a central; se já estiver aberta, fecha (a mesma tecla abre e fecha).
pub fn run() -> Result<()> {
    let s = Settings::load()?;
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false) && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("center")).unwrap_or(false) && pid != std::process::id() as i32 {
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
    std::thread::spawn(|| crate::sound::event("control_center"));
    let (conn, sn) = RustConnection::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let (mx, my, mw, mh) = crate::panelmon::pick(&conn, root, (screen.width_in_pixels as i32, screen.height_in_pixels as i32), &s.display.panel_monitor);
    let (bar_top, bar_bottom, bar_right) = crate::panelmon::bar_reserve(s);
    let (tx, rx) = channel::<St>();
    let st0 = read_state();
    let slots = st0.apps.len().clamp(2, 5);
    let nslots = st0.notifs.len().clamp(1, 4);
    // a janela cabe na área útil do monitor; o que não couber rola (apps e notificações), a parte de cima fica sempre visível
    let (py, max_h) = usable_height(my, mh, bar_top, bar_bottom);
    let full = lay(&st0, slots, nslots).h.ceil();
    let h = full.min(max_h as f64);
    let (pal_map, _) = palette::resolve(s)?;
    let pal = Pal {
        bg: rgb(&pal_map, "bg", "#181825"),
        surface: rgb(&pal_map, "surface", "#313244"),
        surface_hi: rgb(&pal_map, "surface_hi", "#45475a"),
        text: rgb(&pal_map, "text", "#cdd6f4"),
        subtext: rgb(&pal_map, "subtext", "#a6adc8"),
        primary: rgb(&pal_map, "primary", "#cba6f7"),
        on_primary: rgb(&pal_map, "on_primary", "#181825"),
        error: rgb(&pal_map, "error", "#f38ba8"),
    };
    let px = mx + mw - W as i32 - 14 - bar_right;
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
        &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
    )?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-cc\0SerpCC\0")?;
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

    let mut app = App {
        conn,
        win,
        gc,
        h,
        frame: ImageSurface::create(Format::Rgb24, W as i32, h as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        st: st0,
        slots,
        nslots,
        scroll: 0.0,
        nori: None,
        nori_file: String::new(),
        rx,
        tx: tx.clone(),
        cover: None,
        drag: None,
        last_send: Instant::now(),
        hover: None,
        quit: false,
        dirty: true,
    };
    // atualização periódica em segundo plano
    let tx2 = tx.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(2500));
            if tx2.send(read_state()).is_err() {
                break;
            }
        }
    });
    let mut moved = Instant::now();
    while !app.quit {
        while let Some(ev) = app.conn.poll_for_event()? {
            match ev {
                Event::KeyPress(e) => match e.detail {
                    9 => app.quit = true, // Esc
                    116 | 45 => app.scroll_by(48.0), // ↓ / j
                    111 | 44 => app.scroll_by(-48.0), // ↑ / k
                    117 => app.scroll_by(app.h * 0.8), // PageDown
                    112 => app.scroll_by(-app.h * 0.8), // PageUp
                    110 => app.scroll_by(-1e9), // Home
                    115 => app.scroll_by(1e9), // End
                    _ => {}
                },
                Event::ButtonPress(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if x < 0.0 || y < 0.0 || x > W || y > h {
                        app.quit = true;
                        continue;
                    }
                    match e.detail {
                        1 => {
                            if let Some(hh) = app.hit(x, y) {
                                app.click(hh, x);
                            }
                        }
                        3 => match app.hit(x, y) {
                            // botão direito na luz noturna: volta a seguir a agenda
                            Some(Hit::Tile(4)) => act(&app.tx, "/proc/self/exe", vec!["night".into(), "auto".into()], true),
                            // botão direito no Wi-Fi / Bluetooth: abre o seletor de redes / dispositivos
                            Some(Hit::Tile(i @ (0 | 1))) => {
                                let _ = Command::new("/proc/self/exe").args(["net", if i == 0 { "wifi" } else { "bt" }]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                                app.quit = true;
                            }
                            _ => {}
                        },
                        4 | 5 => {
                            if let Some(Hit::Slider(sl)) = app.hit(x, y) {
                                let d = if e.detail == 4 { 0.05 } else { -0.05 };
                                let v = app.slider_value(sl) + d;
                                app.set_slider(sl, v, true);
                            } else {
                                app.scroll_by(if e.detail == 4 { -48.0 } else { 48.0 });
                            }
                        }
                        _ => {}
                    }
                }
                Event::ButtonRelease(e) => {
                    if let Some(sl) = app.drag.take() {
                        app.drag_to(sl, e.event_x as f64, true);
                    }
                }
                Event::MotionNotify(e) => {
                    if let Some(sl) = app.drag {
                        app.drag_to(sl, e.event_x as f64, false);
                    } else if moved.elapsed() > Duration::from_millis(16) {
                        moved = Instant::now();
                        let hv = app.hit(e.event_x as f64, e.event_y as f64);
                        if hv != app.hover {
                            app.hover = hv;
                            app.dirty = true;
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        while let Ok(n) = app.rx.try_recv() {
            if app.drag.is_none() {
                app.st = n;
                app.dirty = true;
            }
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_volume_e_brilho() {
        assert_eq!(parse_wpctl("Volume: 0.50\n"), Some((0.5, false)));
        assert_eq!(parse_wpctl("Volume: 0.30 [MUTED]"), Some((0.3, true)));
        assert_eq!(parse_wpctl(""), None);
        assert_eq!(parse_brightness("amdgpu_bl1,backlight,32765,50%,65535\n"), Some(0.5));
        assert_eq!(parse_brightness("erro"), None);
    }

    #[test]
    fn le_volume_por_aplicativo() {
        let j = r#"[{"index":7,"volume":{"front-left":{"value":32768,"value_percent":"50%"}},"properties":{"application.name":"Brave","media.name":"x"}},
                   {"index":9,"volume":{"mono":{"value":65536}},"properties":{"media.name":"Faixa"}},
                   {"index":10,"volume":{"mono":{"value":1}},"properties":{"application.name":"Brave"}}]"#;
        let a = parse_sink_inputs(j);
        assert_eq!(a.len(), 2, "mesmo app duas vezes aparece uma só");
        assert_eq!((a[0].id, a[0].name.as_str(), a[0].vol), (7, "Brave", 0.5));
        assert_eq!(a[1].name, "Faixa");
        assert!(parse_sink_inputs("lixo").is_empty());
    }

    #[test]
    fn le_o_historico_do_dunst() {
        let j = r#"{"type":"aa{sv}","data":[[
          {"id":{"type":"i","data":3},"appname":{"type":"s","data":"Spotify"},"summary":{"type":"s","data":"Faixa"},"body":{"type":"s","data":"Artista\nlinha 2"},"urgency":{"type":"s","data":"NORMAL"}},
          {"id":{"type":"i","data":9},"appname":{"type":"s","data":"Bateria"},"summary":{"type":"s","data":"Crítica"},"body":{"type":"s","data":""},"urgency":{"type":"s","data":"CRITICAL"}}]]}"#;
        let n = parse_history(j);
        assert_eq!(n.len(), 2);
        assert_eq!((n[0].id, n[0].critical, n[0].app.as_str()), (9, true, "Bateria"), "mais nova primeiro");
        assert_eq!(n[1].body, "Artista linha 2");
        assert!(parse_history("lixo").is_empty());
    }

    #[test]
    fn perfil_de_energia_gira() {
        let p: Vec<String> = ["power-saver", "balanced", "performance"].iter().map(|s| s.to_string()).collect();
        assert_eq!(next_profile("power-saver", &p).as_deref(), Some("balanced"));
        assert_eq!(next_profile("performance", &p).as_deref(), Some("power-saver"));
        assert_eq!(next_profile("x", &p).as_deref(), Some("power-saver"));
        assert_eq!(next_profile("a", &[]), None);
    }

    #[test]
    fn layout_cresce_com_apps_e_acha_cartoes() {
        let mut st = St { bright: Some(0.5), ..Default::default() };
        let a = lay(&st, 3, 1);
        st.apps = vec![AppVol::default(); 2];
        let b = lay(&st, 3, 1);
        assert!(b.h > a.h + 90.0);
        assert_eq!(b.tiles.len(), 6);
        assert!(b.tiles.iter().all(|t| t.0 + t.2 <= W && t.1 + t.3 <= b.h));
    }

    /// 120 combinações: 2 resoluções × 0–5 apps × 0–4 notificações × brilho (com/sem), com barra em cima, embaixo e origem negativa.
    /// A janela cabe na área útil; os controles fixos ficam visíveis; o último item é alcançável rolando e o clique cai nele.
    #[test]
    fn central_cabe_em_qualquer_combinacao() {
        let mut n = 0;
        for (mon_y, mon_h) in [(0, 768), (0, 1080), (-120, 768)] {
            for (bt, bb) in [(58, 0), (0, 58)] {
                for apps in 0..=5usize {
                    for notifs in 0..=4usize {
                        for bright in [true, false] {
                            let mut st = St::default();
                            st.apps = vec![AppVol::default(); apps];
                            st.notifs = vec![Notif::default(); notifs];
                            st.bright = bright.then_some(0.5);
                            let l = lay(&st, apps.min(5), notifs.clamp(1, 4));
                            let (top, max_h) = usable_height(mon_y, mon_h, bt, bb);
                            let view = l.h.ceil().min(max_h as f64);
                            assert!(top >= mon_y && (top + view as i32) <= mon_y + mon_h, "fora da tela: {mon_h}p apps={apps} notifs={notifs}");
                            assert!(l.var_top + 60.0 <= view, "parte fixa não cabe: var_top={} view={view}", l.var_top);
                            // fixos visíveis sem rolar
                            assert!(l.tiles.iter().all(|t| t.1 + t.3 <= l.var_top));
                            assert!(l.sliders.iter().filter(|s| !matches!(s.0, Sl::App(_))).all(|s| s.1 + s.2 <= l.var_top));
                            // rolagem máxima: o último item da região rolável aparece inteiro
                            let max_scroll = (l.h - view).max(0.0);
                            let last_bottom = l.notif_rows.last().map(|r| r + NOTIF_H).unwrap_or(0.0);
                            assert!(last_bottom - max_scroll <= view + 0.5, "último item inalcançável: {mon_h}p apps={apps} notifs={notifs}");
                            // clique: o ponto da tela onde o último item aparece volta para a coordenada dele
                            let screen_y = last_bottom - 3.0 - max_scroll;
                            assert!(screen_y >= l.var_top - 0.5 && screen_y <= view, "fora da região visível");
                            assert!((content_y(screen_y, l.var_top, max_scroll) - (last_bottom - 3.0)).abs() < 0.01);
                            n += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(n, 3 * 2 * 6 * 5 * 2);
    }
}
