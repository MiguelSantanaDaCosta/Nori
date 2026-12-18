// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Central de controle (Super+C): painel no canto superior direito com mídia (capa), atalhos (Wi-Fi, Bluetooth, não perturbe,
//! caffeine, luz noturna, perfil de energia), volume geral, brilho e volume por aplicativo.
//!
//! Mouse: clique nos cartões, arraste os controles, role sobre eles para ajustar. Esc ou clicar fora fecha.
//! O estado é lido em segundo plano (nmcli, bluetoothctl, wpctl, pactl, playerctl, brightnessctl...), então abrir nunca trava.
use crate::ccstate::{self, Action, Backend, Control, Executor, Health, Hub, Model, Msg, Prov, Sys, Target};
use crate::lockui::{Anchor, Rgb, kb_names, rrect, text_at};
use crate::{config::Settings, palette, paths};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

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
    /// URL remota da capa quando ela ainda não está em cache (baixada em segundo plano, sem travar a janela)
    pub cover_url: Option<String>,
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
        // cada fluxo é um controle próprio (identidade = id do sink-input); dois fluxos do mesmo aplicativo NÃO são fundidos
        r.push(AppVol { id, name, vol });
    }
    r
}

/// Onde a capa remota fica em cache (o mesmo nome que o painel de mídia sempre usou).
pub(crate) fn cover_cache_path(url: &str) -> Option<std::path::PathBuf> {
    if !url.starts_with("http") {
        return None;
    }
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    Some(paths::cache_dir().join(format!("cover-{:x}", h.finish())))
}

/// Capa SEM rede: arquivo local ou capa remota que já está em cache.
pub(crate) fn cover_cached(url: &str) -> Option<std::path::PathBuf> {
    if let Some(p) = url.strip_prefix("file://") {
        return Some(std::path::PathBuf::from(p));
    }
    cover_cache_path(url).filter(|p| p.exists())
}

/// Capa com download BLOQUEANTE (usada pelo painel de mídia, que já lê em thread própria). A central usa `ccstate::fetch_cover`.
pub(crate) fn cover_path(url: &str) -> Option<std::path::PathBuf> {
    if let Some(p) = cover_cached(url) {
        return Some(p);
    }
    let p = cover_cache_path(url)?;
    let _ = std::fs::create_dir_all(paths::cache_dir());
    let _ = Command::new("curl").args(["-sL", "-m", "4", "-o"]).arg(&p).arg(url).stderr(Stdio::null()).status();
    p.exists().then_some(p)
}

/// Dados de exemplo para capturas de tela e documentação (NORI_DEMO=1): nada do seu sistema aparece.
pub(crate) fn demo_state() -> St {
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
        media: Some(Media { status: "Playing".into(), artist: "Nirvana".into(), title: "Something in the Way".into(), cover: std::env::var("NORI_DEMO_COVER").ok().map(std::path::PathBuf::from), cover_url: None }),
        notifs: vec![
            Notif { id: 3, app: "Mensagens".into(), summary: "Ana".into(), body: "Vamos almoçar hoje?".into(), critical: false },
            Notif { id: 2, app: "Spotify".into(), summary: "Something in the Way".into(), body: "Nirvana — Nevermind".into(), critical: false },
            Notif { id: 1, app: "Bateria".into(), summary: "Bateria baixa".into(), body: "Conecte o carregador".into(), critical: true },
        ],
    }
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
    /// id do fluxo (sink-input) — não a posição na lista
    App(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Tile(Tile),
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
    notif_h: f64,
    tiles: Vec<(Tile, (f64, f64, f64, f64))>,
    sliders: Vec<(Sl, f64, f64)>, // (qual, y, altura)
    apps_header: Option<f64>,
    /// y onde começa a região rolável (apps e notificações); acima dela tudo é fixo (energia, rede, volume geral, brilho)
    var_top: f64,
    h: f64,
}

/// Cartões de atalho. A identidade é o id (não a posição): mover o cartão de Wi-Fi na ordem continua controlando o Wi-Fi.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tile {
    Wifi,
    Bt,
    Dnd,
    Caf,
    Night,
    Power,
}

impl Tile {
    pub fn from_id(id: &str) -> Option<Tile> {
        Some(match id {
            "wifi" => Tile::Wifi,
            "bluetooth" => Tile::Bt,
            "dnd" => Tile::Dnd,
            "caffeine" => Tile::Caf,
            "night" => Tile::Night,
            "power" => Tile::Power,
            _ => return None,
        })
    }
    pub fn id(self) -> &'static str {
        match self {
            Tile::Wifi => "wifi",
            Tile::Bt => "bluetooth",
            Tile::Dnd => "dnd",
            Tile::Caf => "caffeine",
            Tile::Night => "night",
            Tile::Power => "power",
        }
    }
    fn prov(self) -> Prov {
        match self {
            Tile::Wifi => Prov::Wifi,
            Tile::Bt => Prov::Bluetooth,
            Tile::Dnd => Prov::Notifs,
            Tile::Caf => Prov::Caffeine,
            Tile::Night => Prov::Night,
            Tile::Power => Prov::Power,
        }
    }
    fn control(self) -> Control {
        match self {
            Tile::Wifi => Control::Wifi,
            Tile::Bt => Control::Bt,
            Tile::Dnd => Control::Dnd,
            Tile::Caf => Control::Caf,
            Tile::Night => Control::Night,
            Tile::Power => Control::Profile,
        }
    }
}

/// Opções de aparência vindas de `[central]` no settings.toml (a ordem e a visibilidade dos cartões, o modo compacto).
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub tiles: Vec<Tile>,
    pub compact: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self { tiles: crate::config::CENTRAL_CARDS.iter().filter_map(|i| Tile::from_id(i)).collect(), compact: false }
    }
}

impl Opts {
    pub fn from_settings(s: &Settings) -> Self {
        let ids = s.central.order();
        // lista vazia no TOML = todos os cartões escondidos (decisão do usuário); id ruim já foi filtrado por `order`
        Self { tiles: ids.iter().filter_map(|i| Tile::from_id(i)).collect(), compact: s.central.compact }
    }
    fn metrics(&self) -> Metrics {
        if self.compact { Metrics { tile_h: 46.0, gap: 8.0, notif_h: 44.0, sl_main: 34.0, sl_app: 44.0 } } else { Metrics { tile_h: TILE_H, gap: GAP, notif_h: NOTIF_H, sl_main: 40.0, sl_app: 50.0 } }
    }
}

struct Metrics {
    tile_h: f64,
    gap: f64,
    notif_h: f64,
    sl_main: f64,
    sl_app: f64,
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

fn lay(st: &St, slots: usize, nslots: usize, o: &Opts) -> Lay {
    let m = o.metrics();
    let mut y = PAD + HEAD_H + MEDIA_H + 12.0;
    let tw = (W - 2.0 * PAD - m.gap) / 2.0;
    let mut tiles = vec![];
    for (i, t) in o.tiles.iter().enumerate() {
        tiles.push((*t, (PAD + (i % 2) as f64 * (tw + m.gap), y + (i / 2) as f64 * (m.tile_h + m.gap), tw, m.tile_h)));
    }
    let rows = o.tiles.len().div_ceil(2) as f64;
    y += if rows > 0.0 { rows * m.tile_h + (rows - 1.0) * m.gap + 16.0 } else { 4.0 };
    let mut sliders = vec![(Sl::Master, y, m.sl_main)];
    y += m.sl_main + 4.0;
    if st.bright.is_some() {
        sliders.push((Sl::Bright, y, m.sl_main));
        y += m.sl_main + 4.0;
    }
    let var_top = y;
    let mut apps_header = None;
    let n = st.apps.len().min(slots);
    if n > 0 {
        apps_header = Some(y + 4.0);
        y += 28.0;
        for a in st.apps.iter().take(n) {
            // a identidade do controle é o id do fluxo, não a posição na lista
            sliders.push((Sl::App(a.id), y, m.sl_app));
            y += m.sl_app + 2.0;
        }
    }
    // notificações: cabeçalho + até `nslots` linhas (sempre ao menos uma, com "tudo em dia" quando vazio)
    y += 8.0;
    let notif_head = y + 4.0;
    y += 30.0;
    let mut notif_rows = vec![];
    for _ in 0..nslots.max(1) {
        notif_rows.push(y);
        y += m.notif_h + 6.0;
    }
    Lay { notif_head, notif_rows, notif_h: m.notif_h, tiles, sliders, apps_header, var_top, h: y + PAD - 12.0 }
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
    /// altura máxima na área útil do monitor (a janela cresce/encolhe até aqui conforme chegam apps e notificações)
    max_h: f64,
    frame: ImageSurface,
    pal: Pal,
    font: String,
    m: Model,
    opts: Opts,
    hub: Hub,
    ex: Executor,
    backend: Arc<dyn Backend>,
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    /// deslocamento da região rolável (px)
    scroll: f64,
    nori: Option<ImageSurface>,
    nori_file: String,
    cover: Option<(std::path::PathBuf, Option<ImageSurface>)>,
    /// URL da capa já pedida (não repete o download)
    cover_asked: Option<String>,
    drag: Option<Sl>,
    hover: Option<Hit>,
    /// foco do teclado (anel visível)
    focus: Option<Hit>,
    toast: Option<(String, Instant)>,
    xstate: xkb::State,
    quit: bool,
    dirty: bool,
}

fn sl_target(s: Sl) -> Target {
    match s {
        Sl::Master => Target::Master,
        Sl::Bright => Target::Bright,
        Sl::App(id) => Target::Stream(id),
    }
}

impl App {
    fn lay(&self) -> Lay {
        lay(&self.m.st, self.m.st.apps.len().min(5), self.m.st.notifs.len().clamp(1, 4), &self.opts)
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

    fn tile_rect(&self, t: Tile) -> Option<(f64, f64, f64, f64)> {
        self.lay().tiles.iter().find(|x| x.0 == t).map(|x| x.1)
    }

    /// A janela acompanha o conteúdo: chegaram apps/notificações (ou foram embora) → muda a altura, sem passar da área útil.
    fn resize_if_needed(&mut self) -> Result<()> {
        let want = self.lay().h.ceil().min(self.max_h);
        if (want - self.h).abs() >= 1.0 && self.drag.is_none() {
            self.h = want;
            self.frame = ImageSurface::create(Format::Rgb24, W as i32, want as i32)?;
            self.conn.configure_window(self.win, &ConfigureWindowAux::new().height(want as u32))?;
            self.conn.flush()?;
            self.scroll = self.scroll.min(self.max_scroll());
            self.dirty = true;
        }
        Ok(())
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
        self.dirty = true;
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
        if y >= l.notif_head - 4.0 && y <= l.notif_head + 22.0 && x > W - PAD - 90.0 && !self.m.st.notifs.is_empty() {
            return Some(Hit::NotifClear);
        }
        for (i, ry) in l.notif_rows.iter().enumerate() {
            if y >= *ry && y <= ry + l.notif_h && x >= PAD && x <= W - PAD && i < self.m.st.notifs.len() {
                return Some(Hit::NotifRm(i));
            }
        }
        for (t, r) in &l.tiles {
            if x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3 {
                return Some(Hit::Tile(*t));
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
            Sl::Master => self.m.st.vol,
            Sl::Bright => self.m.st.bright.unwrap_or(0.0),
            Sl::App(id) => self.m.st.apps.iter().find(|a| a.id == id).map(|a| a.vol).unwrap_or(0.0),
        }
    }

    /// Mostra o valor na hora (o controle fica "segurado": respostas de provedores não o sobrescrevem) e entrega ao executor, que
    /// junta pedidos seguidos para o mesmo alvo e manda só o último.
    fn slider_to(&mut self, s: Sl, v: f64) {
        let t = sl_target(s);
        let v = v.clamp(0.0, 1.0);
        self.m.set_local_f(t.control(), v);
        self.ex.set(t, v);
        self.dirty = true;
    }

    fn drag_to(&mut self, s: Sl, x: f64) {
        self.slider_to(s, (x - TRACK_X0) / (TRACK_X1 - TRACK_X0));
    }

    /// Ação discreta (nunca descartada nem fundida). Fila cheia: desfaz a indicação otimista e avisa.
    fn discrete(&mut self, label: &str, prog: &str, args: Vec<String>, refresh: Option<Prov>, control: Option<Control>) {
        let a = Action { label: label.to_string(), prog: prog.to_string(), args, refresh, control };
        if self.ex.submit(a).is_err() {
            if let Some(c) = control {
                self.m.done(c, true);
            }
            self.toast("Muitas ações em andamento: espere um instante");
        }
    }

    fn toggle_mute(&mut self) {
        let v = !self.m.st.mute;
        self.m.set_local_b(Control::Mute, v);
        self.discrete("mudo", "wpctl", vec!["set-mute".into(), "@DEFAULT_AUDIO_SINK@".into(), "toggle".into()], Some(Prov::Audio), Some(Control::Mute));
        self.dirty = true;
    }

    fn activate_tile(&mut self, t: Tile) {
        let me = "/proc/self/exe";
        match t {
            Tile::Wifi => {
                let on = !self.m.st.wifi;
                self.m.set_local_b(Control::Wifi, on);
                self.discrete("Wi-Fi", "nmcli", vec!["radio".into(), "wifi".into(), if on { "on" } else { "off" }.into()], Some(Prov::Wifi), Some(Control::Wifi));
            }
            Tile::Bt => {
                let on = !self.m.st.bt;
                self.m.set_local_b(Control::Bt, on);
                self.discrete("Bluetooth", "bluetoothctl", vec!["power".into(), if on { "on" } else { "off" }.into()], Some(Prov::Bluetooth), Some(Control::Bt));
            }
            Tile::Dnd => {
                let on = !self.m.st.dnd;
                self.m.set_local_b(Control::Dnd, on);
                self.discrete("não perturbe", "dunstctl", vec!["set-paused".into(), "toggle".into()], Some(Prov::Notifs), Some(Control::Dnd));
            }
            Tile::Caf => {
                let on = !self.m.st.caf;
                self.m.set_local_b(Control::Caf, on);
                self.discrete("caffeine", me, vec!["caffeine".into(), "toggle".into()], Some(Prov::Caffeine), Some(Control::Caf));
            }
            Tile::Night => {
                let on = !self.m.st.night;
                self.m.set_local_b(Control::Night, on);
                self.discrete("luz noturna", me, vec!["night".into(), "toggle".into()], Some(Prov::Night), Some(Control::Night));
            }
            Tile::Power => {
                if let Some(n) = next_profile(&self.m.st.prof, &self.m.st.profs) {
                    self.m.set_local_s(Control::Profile, n.clone());
                    self.discrete("energia", "powerprofilesctl", vec!["set".into(), n], Some(Prov::Power), Some(Control::Profile));
                }
            }
        }
        self.dirty = true;
    }

    fn open_picker(&mut self, t: Tile) {
        let _ = Command::new("/proc/self/exe").args(["net", if t == Tile::Wifi { "wifi" } else { "bt" }]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        self.quit = true;
    }

    fn click(&mut self, h: Hit, x: f64) {
        match h {
            Hit::Tile(t) if matches!(t, Tile::Wifi | Tile::Bt) && self.tile_rect(t).is_some_and(|r| x > r.0 + r.2 - 38.0) => self.open_picker(t),
            Hit::Tile(t) => self.activate_tile(t),
            Hit::Slider(s) => {
                self.drag = Some(s);
                self.drag_to(s, x);
            }
            Hit::Mute => self.toggle_mute(),
            Hit::NotifRm(i) => {
                if let Some(n) = self.m.st.notifs.get(i) {
                    let id = n.id;
                    self.m.st.notifs.remove(i);
                    self.discrete("notificação", "dunstctl", vec!["history-rm".into(), id.to_string()], Some(Prov::Notifs), None);
                    self.dirty = true;
                }
            }
            Hit::MediaOpen => {
                let _ = Command::new("/proc/self/exe").arg("media").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
                self.quit = true;
            }
            Hit::NotifClear => {
                self.m.st.notifs.clear();
                self.discrete("limpar notificações", "dunstctl", vec!["history-clear".into()], Some(Prov::Notifs), None);
                self.dirty = true;
            }
            Hit::Prev => self.discrete("anterior", "playerctl", vec!["previous".into()], Some(Prov::Media), None),
            Hit::Next => self.discrete("próxima", "playerctl", vec!["next".into()], Some(Prov::Media), None),
            Hit::Play => self.discrete("tocar/pausar", "playerctl", vec!["play-pause".into()], Some(Prov::Media), None),
        }
    }

    /// Soltou o mouse: o valor final vai para o executor mesmo que o último movimento já tenha sido enviado.
    fn finish_drag(&mut self, x: f64) {
        if let Some(s) = self.drag.take() {
            self.drag_to(s, x);
        }
    }

    /// Chegou algo das threads de trabalho.
    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Update(u) => {
                let ap = self.m.apply(u);
                for c in ap.vanished {
                    if let Control::Stream(id) = c {
                        self.ex.cancel(Target::Stream(id));
                        if self.drag == Some(Sl::App(id)) {
                            self.drag = None; // o fluxo desconectou no meio do arraste
                        }
                    }
                }
                // capa remota: baixa em segundo plano uma vez por URL
                if let Some(m) = &self.m.st.media {
                    if let (None, Some(u)) = (&m.cover, &m.cover_url) {
                        if self.cover_asked.as_deref() != Some(u.as_str()) {
                            self.cover_asked = Some(u.clone());
                            ccstate::fetch_cover(self.backend.clone(), u.clone(), self.tx.clone());
                        }
                    }
                }
                self.dirty |= ap.changed;
            }
            Msg::Cover { url, path } => {
                // só vale se ainda for a capa da música atual (não coloca uma capa atrasada sobre a faixa seguinte)
                if let Some(m) = self.m.st.media.as_mut() {
                    if m.cover_url.as_deref() == Some(url.as_str()) {
                        m.cover = path;
                        self.dirty = true;
                    }
                }
            }
            Msg::Done(d) => {
                let err = d.err.is_some();
                if let Some(e) = &d.err {
                    self.toast(format!("{} falhou: {e}", d.label.split_whitespace().next().unwrap_or("ação")));
                }
                let busy = d.target.is_some_and(|t| self.drag.map(sl_target) == Some(t) || self.ex.has_pending(t));
                if let Some(c) = d.control {
                    if !busy {
                        self.m.done(c, err);
                    }
                }
                if let (Some(p), false) = (d.refresh, busy) {
                    self.hub.refresh_after(p, Duration::from_millis(350));
                }
                self.dirty = true;
            }
        }
    }

    // ── teclado ────────────────────────────────────────────────────────────────
    fn rect_of(&self, h: Hit) -> Option<(f64, f64, f64, f64)> {
        let l = self.lay();
        Some(match h {
            Hit::Tile(t) => self.tile_rect(t)?,
            Hit::Slider(s) => l.sliders.iter().find(|x| x.0 == s).map(|x| (PAD, x.1, W - 2.0 * PAD, x.2))?,
            Hit::Mute => l.sliders.iter().find(|x| x.0 == Sl::Master).map(|x| (PAD, x.1, 40.0, x.2))?,
            Hit::NotifRm(i) => (PAD, *l.notif_rows.get(i)?, W - 2.0 * PAD, l.notif_h),
            Hit::NotifClear => (W - PAD - 90.0, l.notif_head - 4.0, 90.0, 22.0),
            Hit::MediaOpen => (PAD, HEAD_H + PAD, W - 2.0 * PAD, MEDIA_H),
            Hit::Prev => (PAD + MEDIA_H + 10.0, HEAD_H + PAD + MEDIA_H - 44.0, 40.0, 36.0),
            Hit::Play => (PAD + MEDIA_H + 54.0, HEAD_H + PAD + MEDIA_H - 44.0, 40.0, 36.0),
            Hit::Next => (PAD + MEDIA_H + 98.0, HEAD_H + PAD + MEDIA_H - 44.0, 40.0, 36.0),
        })
    }

    /// Ordem do Tab: mídia, cartões (na ordem escolhida), volume (mudo e controle), brilho, apps, notificações.
    fn focus_order(&self) -> Vec<Hit> {
        let l = self.lay();
        let mut v = vec![Hit::MediaOpen, Hit::Prev, Hit::Play, Hit::Next];
        v.extend(l.tiles.iter().map(|t| Hit::Tile(t.0)));
        v.push(Hit::Mute);
        v.extend(l.sliders.iter().map(|s| Hit::Slider(s.0)));
        if !self.m.st.notifs.is_empty() {
            v.push(Hit::NotifClear);
        }
        v.extend((0..self.m.st.notifs.len().min(l.notif_rows.len())).map(Hit::NotifRm));
        v
    }

    fn ensure_visible(&mut self, r: (f64, f64, f64, f64)) {
        let l = self.lay();
        if r.1 < l.var_top {
            return; // a parte de cima é fixa
        }
        let (top, bot) = (r.1, r.1 + r.3);
        if top - self.scroll < l.var_top {
            self.scroll = top - l.var_top;
        } else if bot - self.scroll > self.h {
            self.scroll = bot - self.h + 4.0;
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    fn focus_move(&mut self, dir: i32) {
        let order = self.focus_order();
        if order.is_empty() {
            return;
        }
        let n = order.len() as i32;
        let cur = self.focus.and_then(|f| order.iter().position(|o| *o == f)).map(|i| i as i32);
        let next = match cur {
            None => if dir > 0 { 0 } else { n - 1 },
            Some(i) => (i + dir).rem_euclid(n),
        };
        self.set_focus(order[next as usize]);
    }

    fn set_focus(&mut self, h: Hit) {
        self.focus = Some(h);
        if let Some(r) = self.rect_of(h) {
            self.ensure_visible(r);
        }
        self.dirty = true;
    }

    /// ↑/↓ nos cartões andam por LINHA da grade (2 colunas); fora deles, um item por vez.
    fn focus_vertical(&mut self, dir: i32) {
        if let Some(Hit::Tile(t)) = self.focus {
            let tiles: Vec<Tile> = self.lay().tiles.iter().map(|x| x.0).collect();
            if let Some(i) = tiles.iter().position(|x| *x == t) {
                let j = i as i32 + 2 * dir;
                if j >= 0 && (j as usize) < tiles.len() {
                    self.set_focus(Hit::Tile(tiles[j as usize]));
                    return;
                }
            }
        }
        self.focus_move(dir);
    }

    fn activate_focus(&mut self) {
        match self.focus {
            Some(Hit::Slider(_)) | None => {}
            Some(h) => self.click(h, f64::MIN),
        }
    }

    fn key(&mut self, kc: u32) {
        use xkbcommon::xkb::keysyms as k;
        let code = xkb::Keycode::new(kc);
        let sym = self.xstate.key_get_one_sym(code).raw();
        let utf8 = self.xstate.key_get_utf8(code);
        self.xstate.update_key(code, xkb::KeyDirection::Down);
        match sym {
            k::KEY_Escape => self.quit = true,
            k::KEY_Tab | k::KEY_ISO_Left_Tab => self.focus_move(if sym == k::KEY_ISO_Left_Tab { -1 } else { 1 }),
            k::KEY_Down => self.focus_vertical(1),
            k::KEY_Up => self.focus_vertical(-1),
            k::KEY_Left | k::KEY_Right => {
                let d = if sym == k::KEY_Left { -1 } else { 1 };
                match self.focus {
                    Some(Hit::Slider(s)) => {
                        let v = self.slider_value(s) + 0.05 * d as f64;
                        self.slider_to(s, v);
                    }
                    Some(Hit::Tile(_)) => self.focus_move(d),
                    _ => self.focus_move(d),
                }
            }
            k::KEY_Return | k::KEY_KP_Enter | k::KEY_space => self.activate_focus(),
            k::KEY_Page_Down => self.scroll_by(self.h * 0.8),
            k::KEY_Page_Up => self.scroll_by(-self.h * 0.8),
            k::KEY_Home => self.scroll_by(-1e9),
            k::KEY_End => self.scroll_by(1e9),
            _ => match utf8.as_str() {
                "j" | "J" => self.scroll_by(48.0),
                "k" | "K" => self.scroll_by(-48.0),
                _ => {}
            },
        }
    }

    /// Nome do aplicativo no controle: se há dois fluxos com o mesmo nome, numera para o usuário distinguir.
    fn stream_label(&self, a: &AppVol) -> String {
        let same: Vec<&AppVol> = self.m.st.apps.iter().filter(|x| x.name == a.name).collect();
        if same.len() < 2 {
            return a.name.clone();
        }
        let n = 1 + same.iter().filter(|x| x.id < a.id).count();
        format!("{} ({n})", a.name)
    }

    /// (ícone, nome, subtítulo, ligado) de um cartão, dizendo a verdade sobre carregando / indisponível / erro / operação pendente.
    fn tile_info(&self, t: Tile) -> (&'static str, &'static str, String, bool) {
        let st = &self.m.st;
        let prof = profile_label(&st.prof).to_string();
        let (ic, name, sub, on) = match t {
            Tile::Wifi => ("󰖩", "Wi-Fi", if !st.wifi { "Desligado".into() } else if st.ssid.is_empty() { "Ligado".into() } else { st.ssid.clone() }, st.wifi),
            Tile::Bt => ("󰂯", "Bluetooth", if !st.bt { "Desligado".into() } else if st.bt_dev.is_empty() { "Ligado".into() } else { st.bt_dev.clone() }, st.bt),
            Tile::Dnd => ("󰂛", "Não perturbe", if st.dnd { "Ativo".into() } else { "Desligado".into() }, st.dnd),
            Tile::Caf => ("󰅶", "Caffeine", if st.caf { "Tela sempre ligada".into() } else { "Desligado".into() }, st.caf),
            Tile::Night => ("󰖔", "Luz noturna", match (st.night, st.night_manual) { (true, Some(_)) => "Ligada · manual".into(), (false, Some(_)) => "Desligada · manual".into(), (true, None) => "Ligada".into(), (false, None) => "Desligada".into() }, st.night),
            Tile::Power => ("󰓅", "Energia", if prof.is_empty() { "—".into() } else { prof }, !st.prof.is_empty() && st.prof != "power-saver"),
        };
        let (sub, on) = match self.m.health_of(t.prov()) {
            Health::Loading => ("Carregando…".to_string(), false),
            Health::Unavailable(_) => ("Indisponível".to_string(), false),
            Health::Error(_) => (format!("{sub} · sem resposta"), on),
            Health::Ready if self.m.is_held(t.control()) => (format!("{sub} …"), on),
            Health::Ready => (sub, on),
        };
        (ic, name, sub, on)
    }

    /// Anel de foco do teclado e aviso de erro, por cima de tudo.
    fn draw_overlays(&self, cr: &Context, l: &Lay) {
        let p = &self.pal;
        if let Some(r) = self.focus.and_then(|f| self.rect_of(f)) {
            cr.save().ok();
            if r.1 >= l.var_top {
                cr.rectangle(0.0, l.var_top, W, self.h - l.var_top);
                cr.clip();
                cr.translate(0.0, -self.scroll.min((l.h - self.h).max(0.0)));
            }
            rrect(cr, r.0 - 2.0, r.1 - 2.0, r.2 + 4.0, r.3 + 4.0, 12.0);
            cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
            cr.restore().ok();
        }
        if let Some((msg, t)) = &self.toast {
            if t.elapsed() < Duration::from_secs(4) {
                rrect(cr, PAD, self.h - 38.0, W - 2.0 * PAD, 28.0, 10.0);
                cr.set_source_rgba(p.error[0], p.error[1], p.error[2], 0.95);
                let _ = cr.fill();
                text_at(cr, msg, &self.font, PAD + 10.0, self.h - 33.0, 12.0, p.bg, 1.0, true, Anchor::Left, false);
            }
        }
    }


    fn load_cover(&mut self) {
        let want = self.m.st.media.as_ref().and_then(|m| m.cover.clone());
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
        let f = if self.m.st.dnd { "nori-sono.png" } else if self.m.st.notifs.iter().any(|n| n.critical) { "nori-brava.png" } else { "nori.png" };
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
        match &self.m.st.media {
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
        let st = &self.m.st;
        for (t, (x, y, w, h)) in l.tiles.iter().copied() {
            let (ic, name, sub, on) = &self.tile_info(t);
            rrect(&cr, x, y, w, h, 18.0);
            col(if *on { p.primary } else if self.hover == Some(Hit::Tile(t)) { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            let (fg, fg2) = if *on { (p.on_primary, p.on_primary) } else { (p.text, p.subtext) };
            text_at(&cr, ic, ICONS, x + 16.0, y + h / 2.0 - 12.0, 24.0, fg, 1.0, false, Anchor::Left, false);
            cr.save().ok();
            cr.rectangle(x + 52.0, y, w - 60.0, h);
            cr.clip();
            text_at(&cr, name, &font, x + 52.0, y + 12.0, 14.0, fg, 1.0, true, Anchor::Left, false);
            if matches!(t, Tile::Wifi | Tile::Bt) {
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
                    slider(&cr, *s, *y, *h, ic, None, st.vol, st.mute || !matches!(self.m.health_of(Prov::Audio), Health::Ready));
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
            if let Sl::App(id) = *s {
                if let Some(a) = st.apps.iter().find(|a| a.id == id) {
                    slider(&cr, *s, *y, *h, "󰎆", Some(&self.stream_label(a)), a.vol, false);
                }
            }
        }
        if let Some(hy) = l.apps_header {
            text_at(&cr, "Aplicativos", &font, PAD + 4.0, hy, 12.0, p.subtext, 1.0, true, Anchor::Left, false);
        }
        // ── notificações
        let nn = self.m.st.notifs.len();
        text_at(&cr, &if nn > 0 { format!("Notificações · {nn}") } else { "Notificações".to_string() }, &font, PAD + 4.0, l.notif_head, 12.0, p.subtext, 1.0, true, Anchor::Left, false);
        if nn > 0 {
            let hot = self.hover == Some(Hit::NotifClear);
            text_at(&cr, "Limpar", &font, W - PAD - 4.0, l.notif_head, 12.0, if hot { p.primary } else { p.subtext }, 1.0, true, Anchor::Right, false);
        }
        if nn == 0 {
            rrect(&cr, PAD, l.notif_rows[0], W - 2.0 * PAD, l.notif_h, 16.0);
            col(p.surface);
            let _ = cr.fill();
            text_at(&cr, "Tudo em dia ✨", &font, W / 2.0, l.notif_rows[0] + 16.0, 14.0, p.subtext, 1.0, false, Anchor::Center, false);
        }
        for (i, ry) in l.notif_rows.iter().enumerate() {
            let Some(n) = self.m.st.notifs.get(i) else { break };
            rrect(&cr, PAD, *ry, W - 2.0 * PAD, l.notif_h, 16.0);
            col(if self.hover == Some(Hit::NotifRm(i)) { p.surface_hi } else { p.surface });
            let _ = cr.fill();
            // barra de cor à esquerda: crítica em erro, as demais no tema
            rrect(&cr, PAD + 8.0, *ry + 10.0, 4.0, l.notif_h - 20.0, 2.0);
            col(if n.critical { p.error } else { p.primary });
            let _ = cr.fill();
            cr.save().ok();
            cr.rectangle(PAD + 22.0, *ry, W - 2.0 * PAD - 34.0, l.notif_h);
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
        self.draw_overlays(&cr, &l);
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
    let opts = Opts::from_settings(s);
    let model = Model::new();
    // a janela cabe na área útil do monitor; o que não couber rola (apps e notificações), a parte de cima fica sempre visível.
    // A PRIMEIRA tela é a estrutura com "carregando": nenhum serviço é consultado antes de ela aparecer.
    let (py, max_h) = usable_height(my, mh, bar_top, bar_bottom);
    let h = lay(&model.st, 0, 1, &opts).h.ceil().min(max_h as f64);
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
    // largura limitada à área útil: nunca começa antes da borda esquerda do monitor
    let px = (mx + mw - W as i32 - 14 - bar_right).max(mx + 4);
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
        &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::EXPOSURE),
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
    // teclas pelo mapa XKB (layout do usuário), não por códigos fixos
    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let kn = kb_names();
    let keymap = xkb::Keymap::new_from_names(&ctx, &kn.rules, &kn.model, &kn.layout, &kn.variant, if kn.options.is_empty() { None } else { Some(kn.options.clone()) }, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .or_else(|| xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS))
        .context("não consegui montar o mapa de teclas")?;
    let xstate = xkb::State::new(&keymap);

    let backend: Arc<dyn Backend> = Arc::new(Sys);
    let (tx, rx) = channel::<Msg>();
    let hub = Hub::new(backend.clone(), tx.clone());
    let ex = Executor::new(backend.clone(), tx.clone());
    let mut app = App {
        conn,
        win,
        gc,
        h,
        max_h: max_h as f64,
        frame: ImageSurface::create(Format::Rgb24, W as i32, h as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        m: model,
        opts,
        hub,
        ex,
        backend,
        rx,
        tx,
        scroll: 0.0,
        nori: None,
        nori_file: String::new(),
        cover: None,
        cover_asked: None,
        drag: None,
        hover: None,
        focus: None,
        toast: None,
        xstate,
        quit: false,
        dirty: true,
    };
    // primeiro quadro AGORA; só depois os provedores começam a responder (cada um por conta própria)
    app.draw();
    app.present()?;
    app.hub.tick();
    let mut last_tick = Instant::now();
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
                    if x < 0.0 || y < 0.0 || x > W || y > app.h {
                        app.quit = true;
                        continue;
                    }
                    match e.detail {
                        1 => {
                            if let Some(hh) = app.hit(x, y) {
                                app.focus = Some(hh);
                                app.click(hh, x);
                            }
                        }
                        3 => match app.hit(x, y) {
                            // botão direito na luz noturna: volta a seguir a agenda
                            Some(Hit::Tile(Tile::Night)) => app.discrete("luz noturna", "/proc/self/exe", vec!["night".into(), "auto".into()], Some(Prov::Night), None),
                            // botão direito no Wi-Fi / Bluetooth: abre o seletor de redes / dispositivos
                            Some(Hit::Tile(t @ (Tile::Wifi | Tile::Bt))) => app.open_picker(t),
                            _ => {}
                        },
                        4 | 5 => {
                            if let Some(Hit::Slider(sl)) = app.hit(x, y) {
                                let d = if e.detail == 4 { 0.05 } else { -0.05 };
                                let v = app.slider_value(sl) + d;
                                app.slider_to(sl, v);
                            } else {
                                app.scroll_by(if e.detail == 4 { -48.0 } else { 48.0 });
                            }
                        }
                        _ => {}
                    }
                }
                Event::ButtonRelease(e) => app.finish_drag(e.event_x as f64),
                Event::MotionNotify(e) => {
                    if let Some(sl) = app.drag {
                        app.drag_to(sl, e.event_x as f64);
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
        // respostas dos provedores e das ações: aplicadas SEMPRE (o controle em uso mantém o valor local; o resto continua vivo)
        while let Ok(msg) = app.rx.try_recv() {
            app.handle(msg);
        }
        if last_tick.elapsed() >= Duration::from_millis(2500) {
            last_tick = Instant::now();
            app.hub.tick();
        }
        if app.toast.as_ref().is_some_and(|(_, t)| t.elapsed() >= Duration::from_secs(4)) {
            app.toast = None;
            app.dirty = true;
        }
        app.resize_if_needed()?;
        if app.dirty {
            app.draw();
            app.present()?;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // fecha a janela primeiro (o usuário vê o painel sumir na hora) e só então entrega o que ficou na fila (o valor final de um arraste)
    app.hub.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = app.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
    let _ = app.conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let _ = app.conn.destroy_window(app.win);
    let _ = app.conn.flush();
    app.ex.shutdown();
    app.ex.drain(Duration::from_millis(1500));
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
        assert_eq!(a.len(), 3, "dois fluxos do mesmo aplicativo continuam SEPARADOS (identidade = id do fluxo)");
        assert_eq!((a[0].id, a[0].name.as_str(), a[0].vol), (7, "Brave", 0.5));
        assert_eq!((a[1].id, a[1].name.as_str()), (9, "Faixa"));
        assert_eq!((a[2].id, a[2].name.as_str()), (10, "Brave"));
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
        let a = lay(&st, 3, 1, &Opts::default());
        st.apps = vec![AppVol::default(); 2];
        let b = lay(&st, 3, 1, &Opts::default());
        assert!(b.h > a.h + 90.0);
        assert_eq!(b.tiles.len(), 6);
        assert!(b.tiles.iter().all(|t| t.1.0 + t.1.2 <= W && t.1.1 + t.1.3 <= b.h));
    }

    #[test]
    fn ordem_visibilidade_e_compacto_dos_cartoes() {
        let mut s = Settings::default();
        s.central.cards = "power, wifi ,wifi,xyz".into();
        let o = Opts::from_settings(&s);
        assert_eq!(o.tiles, vec![Tile::Power, Tile::Wifi], "ordem escolhida; repetido e desconhecido são ignorados");
        let st = St::default();
        let l = lay(&st, 0, 1, &o);
        assert_eq!(l.tiles.iter().map(|t| t.0).collect::<Vec<_>>(), vec![Tile::Power, Tile::Wifi]);
        // o cartão de Wi-Fi continua sendo Wi-Fi depois de mudar de lugar: a identidade é o id, não a posição
        let wifi = l.tiles.iter().find(|t| t.0 == Tile::Wifi).unwrap().1;
        assert!(wifi.0 > PAD + 1.0, "foi para a segunda coluna");
        assert_eq!(Tile::from_id("wifi"), Some(Tile::Wifi));
        assert_eq!(Opts::default().tiles.len(), 6, "o padrão mostra todos, na ordem de sempre");
        assert!(Opts::default().tiles.iter().map(|t| t.id()).eq(crate::config::CENTRAL_CARDS.iter().copied()));
        // escondidos: a grade some e a janela encolhe
        s.central.cards = "wifi".into();
        let l1 = lay(&st, 0, 1, &Opts::from_settings(&s));
        assert!(l1.h < lay(&st, 0, 1, &Opts::default()).h - 100.0);
        // compacto: linhas mais baixas
        s.central.cards = crate::config::CENTRAL_CARDS.join(",");
        s.central.compact = true;
        let lc = lay(&st, 0, 1, &Opts::from_settings(&s));
        assert!(lc.h < lay(&st, 0, 1, &Opts::default()).h - 40.0, "compacto cabe mais: {} vs {}", lc.h, lay(&st, 0, 1, &Opts::default()).h);
        // validação: cartão desconhecido ou repetido é erro (e não há erro no padrão)
        s.central.cards = "wifi,wifi,foo".into();
        let e = s.validate();
        assert!(e.iter().any(|m| m.contains("foo")) && e.iter().any(|m| m.contains("mais de uma vez")), "{e:?}");
        assert!(Settings::default().validate().is_empty());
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
                        for (bright, compact) in [(true, false), (false, false), (true, true), (false, true)] {
                            let mut st = St::default();
                            st.apps = vec![AppVol::default(); apps];
                            st.notifs = vec![Notif::default(); notifs];
                            st.bright = bright.then_some(0.5);
                            let l = lay(&st, apps.min(5), notifs.clamp(1, 4), &Opts { compact, ..Opts::default() });
                            let (top, max_h) = usable_height(mon_y, mon_h, bt, bb);
                            let view = l.h.ceil().min(max_h as f64);
                            assert!(top >= mon_y && (top + view as i32) <= mon_y + mon_h, "fora da tela: {mon_h}p apps={apps} notifs={notifs}");
                            assert!(l.var_top + 60.0 <= view, "parte fixa não cabe: var_top={} view={view}", l.var_top);
                            // fixos visíveis sem rolar
                            assert!(l.tiles.iter().all(|t| t.1.1 + t.1.3 <= l.var_top));
                            assert!(l.sliders.iter().filter(|s| !matches!(s.0, Sl::App(_))).all(|s| s.1 + s.2 <= l.var_top));
                            // rolagem máxima: o último item da região rolável aparece inteiro
                            let max_scroll = (l.h - view).max(0.0);
                            let last_bottom = l.notif_rows.last().map(|r| r + l.notif_h).unwrap_or(0.0);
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
        assert_eq!(n, 3 * 2 * 6 * 5 * 4);
    }
}
