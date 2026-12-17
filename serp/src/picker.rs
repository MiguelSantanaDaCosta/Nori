// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Seletor de wallpapers do serp (Super+W): grade de miniaturas, busca, modo de comandos com `:` e sugestões, playlist, favoritos.
//! Inspirado no wallpaper-selector do Aino-Chan (Quickshell/Wayland), refeito para o X11 do bspwm: x11rb + cairo/pango + xkbcommon.
//!
//! Teclas: setas/PgUp/PgDn/Home/End navegam · Enter aplica · Esc limpa/fecha · digite para filtrar · `:` abre os comandos
//! (`:help` lista tudo) · Shift+clique marca para a playlist · Shift+Enter inicia a playlist · duplo clique aplica · clicar fora fecha.
use crate::lockui::{Anchor, Rgb, kb_names, layout, rrect, text_at};
use crate::{apply, config::Settings, paths, palette};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

const THUMB: u32 = 360;
const EXTS_IMG: &[&str] = &["jpg", "jpeg", "png", "webp"];
const EXTS_VID: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "gif"];

const COMMANDS: &[(&str, &str)] = &[
    (":help", "mostra esta ajuda (:h)"),
    (":random", "aplica um wallpaper aleatório (:r)"),
    (":randomstatic", "aleatório só entre imagens (:rs)"),
    (":randomfav", "aleatório entre os favoritos (:rf)"),
    (":static", "mostra só imagens (:s)"),
    (":dynamic", "mostra só vídeos e GIFs (:d)"),
    (":all", "tira os filtros (:a)"),
    (":favorite", "marca/desmarca o item atual como favorito (:f)"),
    (":favorites", "mostra só os favoritos (:fs)"),
    (":sort", "ordem: name | recent | size"),
    (":setfolder", "troca a pasta de wallpapers (:sf) — Tab completa o caminho"),
    (":scale", "tamanho das miniaturas, 50 a 200 (%)"),
    (":playlist", "playlist com os marcados: :playlist <minutos> (:pl)"),
    (":playlistshuffle", "mesma coisa, em ordem aleatória (:pls)"),
    (":playlist stop", "para a playlist"),
    (":clear", "desmarca todos os itens da playlist"),
    (":reload", "relê a pasta e refaz as miniaturas que faltam"),
    (":quit", "fecha (:q)"),
];

// ───────────────────────── dados ─────────────────────────
#[derive(Clone)]
struct Item {
    path: PathBuf,
    name: String,
    video: bool,
    mtime: u64,
    size: u64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Prefs {
    sort: String,
    scale: u32,
    favs: Vec<String>,
}
impl Default for Prefs {
    fn default() -> Self {
        Self { sort: "name".into(), scale: 100, favs: vec![] }
    }
}
fn prefs_path() -> PathBuf {
    paths::state_dir().join("picker.json")
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Playlist {
    pub active: bool,
    pub minutes: u32,
    pub shuffle: bool,
    pub items: Vec<String>,
    pub idx: usize,
}
pub fn playlist_path() -> PathBuf {
    paths::state_dir().join("playlist.json")
}
pub fn read_playlist() -> Playlist {
    std::fs::read_to_string(playlist_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
pub fn write_playlist(p: &Playlist) {
    let _ = std::fs::create_dir_all(paths::state_dir());
    if let Ok(j) = serde_json::to_string_pretty(p) {
        let _ = std::fs::write(playlist_path(), j);
    }
}

fn scan(dir: &Path) -> Vec<Item> {
    let mut v = vec![];
    fn walk(d: &Path, depth: u32, out: &mut Vec<Item>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 2 {
                    walk(&p, depth + 1, out);
                }
                continue;
            }
            let ext = p.extension().and_then(|x| x.to_str()).map(str::to_lowercase).unwrap_or_default();
            let video = EXTS_VID.contains(&ext.as_str());
            if !video && !EXTS_IMG.contains(&ext.as_str()) {
                continue;
            }
            let md = e.metadata().ok();
            let mtime = md.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(Item { path: p, name, video, mtime, size: md.map(|m| m.len()).unwrap_or(0) });
        }
    }
    walk(dir, 0, &mut v);
    v
}

// ───────────────────────── miniaturas em segundo plano ─────────────────────────
type ThumbMsg = (PathBuf, Option<Vec<u8>>);

struct Pool {
    q: Arc<(Mutex<VecDeque<(PathBuf, bool)>>, Condvar)>,
    rx: Receiver<ThumbMsg>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

fn thumb_cache(path: &Path, mtime: u64) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (path, mtime, THUMB).hash(&mut h);
    paths::cache_dir().join("thumbs-picker").join(format!("{:016x}.png", h.finish()))
}

/// BGRA (pré-multiplicado = opaco) THUMB x THUMB, do cache ou gerado agora.
fn make_thumb(path: &Path, video: bool) -> Option<Vec<u8>> {
    let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let cache = thumb_cache(path, mtime);
    let img = if let Ok(i) = image::open(&cache) {
        i
    } else {
        let src = if video {
            let out = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-ss", "1", "-i"]).arg(path).args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "-"]).output().ok()?;
            let out = if out.stdout.is_empty() {
                std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-i"]).arg(path).args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "-"]).output().ok()?
            } else {
                out
            };
            image::load_from_memory(&out.stdout).ok()?
        } else {
            // formatos que o `image` não lê (alguns webp/png exóticos): o ImageMagick quebra o galho
            match image::open(path) {
                Ok(i) => i,
                Err(_) => {
                    let out = std::process::Command::new(crate::paths::magick()).arg(format!("{}[0]", path.display())).arg("png:-").output().ok()?;
                    image::load_from_memory(&out.stdout).ok()?
                }
            }
        };
        let (iw, ih) = (src.width() as f64, src.height() as f64);
        let k = (THUMB as f64 / iw).max(THUMB as f64 / ih);
        let (nw, nh) = (((iw * k).round() as u32).max(THUMB), ((ih * k).round() as u32).max(THUMB));
        let big = image::imageops::resize(&src.to_rgba8(), nw, nh, image::imageops::FilterType::Triangle);
        let crop = image::imageops::crop_imm(&big, (nw - THUMB) / 2, (nh - THUMB) / 2, THUMB, THUMB).to_image();
        let _ = std::fs::create_dir_all(cache.parent()?);
        let _ = crop.save(&cache);
        image::DynamicImage::ImageRgba8(crop)
    };
    let rgba = img.to_rgba8();
    let mut out = Vec::with_capacity((THUMB * THUMB * 4) as usize);
    for p in rgba.pixels() {
        out.extend_from_slice(&[p[2], p[1], p[0], 255]);
    }
    (out.len() == (THUMB * THUMB * 4) as usize).then_some(out)
}

impl Pool {
    fn new(n: usize) -> Self {
        let q: Arc<(Mutex<VecDeque<(PathBuf, bool)>>, Condvar)> = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let (tx, rx): (Sender<ThumbMsg>, Receiver<ThumbMsg>) = channel();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        for _ in 0..n {
            let (q, tx, stop) = (q.clone(), tx.clone(), stop.clone());
            std::thread::spawn(move || {
                loop {
                    let job = {
                        let (m, cv) = &*q;
                        let mut g = m.lock().unwrap();
                        loop {
                            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                                return;
                            }
                            if let Some(j) = g.pop_front() {
                                break j;
                            }
                            g = cv.wait_timeout(g, Duration::from_millis(300)).unwrap().0;
                        }
                    };
                    let r = make_thumb(&job.0, job.1);
                    if tx.send((job.0, r)).is_err() {
                        return;
                    }
                }
            });
        }
        Self { q, rx, stop }
    }
    /// Põe na FRENTE da fila (os mais perto do que está na tela primeiro).
    fn request_front(&self, items: Vec<(PathBuf, bool)>) {
        let (m, cv) = &*self.q;
        let mut g = m.lock().unwrap();
        for it in items.into_iter().rev() {
            g.push_front(it);
        }
        cv.notify_all();
    }
    fn clear(&self) {
        self.q.0.lock().unwrap().clear();
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.q.1.notify_all();
    }
}

// ───────────────────────── aplicativo ─────────────────────────
#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Static,
    Dynamic,
    Favs,
}

enum Action {
    Set(PathBuf),
    Random(Filter),
    Playlist,
}

struct Pal {
    bg: Rgb,
    surface: Rgb,
    surface_hi: Rgb,
    text: Rgb,
    subtext: Rgb,
    primary: Rgb,
    on_primary: Rgb,
    outline: Rgb,
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

struct App {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    w: u32,
    h: u32,
    frame: ImageSurface,
    pal: Pal,
    font: String,
    folder: PathBuf,
    items: Vec<Item>,
    view: Vec<usize>,
    sel: usize,
    scroll: f64,
    scroll_target: f64,
    query: String,
    filter: Filter,
    prefs: Prefs,
    marks: Vec<PathBuf>,
    thumbs: HashMap<PathBuf, ImageSurface>,
    requested: HashSet<PathBuf>,
    pool: Pool,
    status: Option<(String, Instant)>,
    help: bool,
    sug: Vec<(String, String)>,
    sug_sel: usize,
    xstate: xkb::State,
    compose: Option<xkb::compose::State>,
    last_click: (Instant, usize),
    current: Option<PathBuf>,
    action: Option<Action>,
    quit: bool,
    dirty: bool,
}

impl App {
    fn ts(&self) -> f64 {
        (THUMB as f64 * 0.6) * self.prefs.scale as f64 / 100.0
    }
    fn cell(&self) -> (f64, f64) {
        let ts = self.ts();
        (ts, ts + 36.0)
    }
    fn cols(&self) -> usize {
        let (cw, _) = self.cell();
        (((self.w as f64 - 48.0 + 14.0) / (cw + 14.0)).floor() as usize).max(1)
    }
    fn grid_top(&self) -> f64 {
        120.0
    }
    fn view_h(&self) -> f64 {
        self.h as f64 - self.grid_top() - 16.0
    }
    fn rows(&self) -> usize {
        self.view.len().div_ceil(self.cols())
    }
    fn max_scroll(&self) -> f64 {
        let (_, ch) = self.cell();
        (self.rows() as f64 * (ch + 14.0) - self.view_h()).max(0.0)
    }
    fn is_fav(&self, p: &Path) -> bool {
        self.prefs.favs.iter().any(|f| Path::new(f) == p)
    }

    fn save_prefs(&self) {
        let _ = std::fs::create_dir_all(paths::state_dir());
        if let Ok(j) = serde_json::to_string_pretty(&self.prefs) {
            let _ = std::fs::write(prefs_path(), j);
        }
    }

    fn say(&mut self, m: impl Into<String>) {
        self.status = Some((m.into(), Instant::now()));
        self.dirty = true;
    }

    /// Refaz a lista visível (filtro, busca e ordem) mantendo, se possível, o item selecionado.
    fn rebuild(&mut self) {
        let keep = self.view.get(self.sel).copied();
        let q: Vec<String> = if self.query.starts_with(':') { vec![] } else { self.query.to_lowercase().split_whitespace().map(String::from).collect() };
        let mut v: Vec<usize> = (0..self.items.len())
            .filter(|&i| {
                let it = &self.items[i];
                let f = match self.filter {
                    Filter::All => true,
                    Filter::Static => !it.video,
                    Filter::Dynamic => it.video,
                    Filter::Favs => self.is_fav(&it.path),
                };
                f && q.iter().all(|t| it.name.to_lowercase().contains(t))
            })
            .collect();
        match self.prefs.sort.as_str() {
            "recent" => v.sort_by(|&a, &b| self.items[b].mtime.cmp(&self.items[a].mtime)),
            "size" => v.sort_by(|&a, &b| self.items[b].size.cmp(&self.items[a].size)),
            _ => v.sort_by(|&a, &b| self.items[a].name.to_lowercase().cmp(&self.items[b].name.to_lowercase())),
        }
        self.view = v;
        self.sel = keep.and_then(|k| self.view.iter().position(|&i| i == k)).unwrap_or(0).min(self.view.len().saturating_sub(1));
        self.scroll_target = self.scroll_target.clamp(0.0, self.max_scroll());
        self.ensure_visible(true);
        self.request_visible();
        self.dirty = true;
    }

    fn ensure_visible(&mut self, _instant: bool) {
        if self.view.is_empty() {
            return;
        }
        let (_, ch) = self.cell();
        let row = (self.sel / self.cols()) as f64;
        let top = row * (ch + 14.0);
        let bot = top + ch;
        if top < self.scroll_target {
            self.scroll_target = top;
        } else if bot > self.scroll_target + self.view_h() {
            self.scroll_target = bot - self.view_h();
        }
        self.scroll_target = self.scroll_target.clamp(0.0, self.max_scroll());
    }

    fn request_visible(&mut self) {
        if self.view.is_empty() {
            return;
        }
        let (_, ch) = self.cell();
        let cols = self.cols();
        let first = ((self.scroll_target / (ch + 14.0)).floor().max(0.0) as usize).saturating_sub(1) * cols;
        let last = (((self.scroll_target + self.view_h()) / (ch + 14.0)).ceil() as usize + 2) * cols;
        let mut want = vec![];
        for &i in self.view.iter().skip(first).take(last.saturating_sub(first)) {
            let it = &self.items[i];
            if !self.thumbs.contains_key(&it.path) && self.requested.insert(it.path.clone()) {
                want.push((it.path.clone(), it.video));
            }
        }
        // o resto da pasta vai atrás, para estar pronto quando você rolar
        let mut rest = vec![];
        for &i in &self.view {
            let it = &self.items[i];
            if !self.thumbs.contains_key(&it.path) && self.requested.insert(it.path.clone()) {
                rest.push((it.path.clone(), it.video));
            }
        }
        want.extend(rest);
        if !want.is_empty() {
            self.pool.request_front(want);
        }
    }

    fn pump_thumbs(&mut self) {
        while let Ok((p, data)) = self.pool.rx.try_recv() {
            if let Some(d) = data {
                if let Ok(s) = ImageSurface::create_for_data(d, Format::Rgb24, THUMB as i32, THUMB as i32, (THUMB * 4) as i32) {
                    self.thumbs.insert(p, s);
                    self.dirty = true;
                }
            }
        }
    }

    fn suggestions(&mut self) {
        self.sug.clear();
        self.sug_sel = 0;
        let q = self.query.clone();
        if !q.starts_with(':') {
            return;
        }
        let lower = q.to_lowercase();
        // caminho: ":setfolder /home/…" completa pastas
        for pre in [":setfolder ", ":sf "] {
            if let Some(rest) = lower.strip_prefix(pre) {
                let raw = &q[pre.len()..];
                let _ = rest;
                let exp = paths::expand(raw).display().to_string();
                let (dir, base) = match exp.rfind('/') {
                    Some(i) => (exp[..=i].to_string(), exp[i + 1..].to_lowercase()),
                    None => ("/".to_string(), exp.to_lowercase()),
                };
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    let mut ds: Vec<String> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.') && n.to_lowercase().contains(&base)).collect();
                    ds.sort();
                    for n in ds.into_iter().take(8) {
                        self.sug.push((format!("{pre}{dir}{n}/"), String::new()));
                    }
                }
                return;
            }
        }
        if q.contains(' ') && !lower.starts_with(":sort ") {
            return;
        }
        if lower.starts_with(":sort ") {
            for o in ["name", "recent", "size"] {
                if format!(":sort {o}").starts_with(&lower) && format!(":sort {o}") != lower {
                    self.sug.push((format!(":sort {o}"), String::new()));
                }
            }
            return;
        }
        for (c, d) in COMMANDS {
            if c.starts_with(&lower) && *c != lower {
                self.sug.push((c.to_string(), d.to_string()));
            }
        }
        self.sug.truncate(8);
    }

    fn mark_toggle(&mut self, idx: usize) {
        let Some(&i) = self.view.get(idx) else { return };
        let p = self.items[i].path.clone();
        if let Some(pos) = self.marks.iter().position(|m| *m == p) {
            self.marks.remove(pos);
        } else {
            self.marks.push(p);
        }
        self.dirty = true;
    }

    fn start_playlist(&mut self, minutes: u32, shuffle: bool) {
        let items: Vec<String> = if self.marks.is_empty() { self.view.iter().map(|&i| self.items[i].path.display().to_string()).collect() } else { self.marks.iter().map(|p| p.display().to_string()).collect() };
        if items.is_empty() {
            self.say("nada para a playlist");
            return;
        }
        write_playlist(&Playlist { active: true, minutes: minutes.max(1), shuffle, items, idx: 0 });
        self.action = Some(Action::Playlist);
        self.quit = true;
    }

    fn command(&mut self, raw: &str) {
        let raw = raw.trim().to_string();
        let mut it = raw.splitn(2, ' ');
        let cmd = it.next().unwrap_or("").to_lowercase();
        let arg = it.next().unwrap_or("").trim().to_string();
        match cmd.as_str() {
            ":help" | ":h" => self.help = true,
            ":quit" | ":q" => self.quit = true,
            ":random" | ":r" => {
                self.action = Some(Action::Random(Filter::All));
                self.quit = true;
            }
            ":randomstatic" | ":rs" => {
                self.action = Some(Action::Random(Filter::Static));
                self.quit = true;
            }
            ":randomfav" | ":rf" => {
                if self.prefs.favs.is_empty() {
                    self.say("nenhum favorito ainda (use :favorite)");
                } else {
                    self.action = Some(Action::Random(Filter::Favs));
                    self.quit = true;
                }
            }
            ":static" | ":s" => {
                self.filter = Filter::Static;
                self.query.clear();
                self.rebuild();
                self.say("só imagens");
            }
            ":dynamic" | ":d" => {
                self.filter = Filter::Dynamic;
                self.query.clear();
                self.rebuild();
                self.say("só vídeos e GIFs");
            }
            ":all" | ":a" => {
                self.filter = Filter::All;
                self.query.clear();
                self.rebuild();
                self.say("sem filtros");
            }
            ":favorites" | ":fs" => {
                self.filter = Filter::Favs;
                self.query.clear();
                self.rebuild();
                self.say("só favoritos");
            }
            ":favorite" | ":f" => {
                if let Some(&i) = self.view.get(self.sel) {
                    let p = self.items[i].path.display().to_string();
                    if let Some(pos) = self.prefs.favs.iter().position(|f| *f == p) {
                        self.prefs.favs.remove(pos);
                        self.say("removido dos favoritos");
                    } else {
                        self.prefs.favs.push(p);
                        self.say("★ adicionado aos favoritos");
                    }
                    self.save_prefs();
                }
                self.query.clear();
            }
            ":sort" => {
                if ["name", "recent", "size"].contains(&arg.as_str()) {
                    self.prefs.sort = arg.clone();
                    self.save_prefs();
                    self.query.clear();
                    self.rebuild();
                    self.say(format!("ordem: {arg}"));
                } else {
                    self.say("uso: :sort name | recent | size");
                }
            }
            ":scale" => match arg.parse::<u32>() {
                Ok(n) if (50..=200).contains(&n) => {
                    self.prefs.scale = n;
                    self.save_prefs();
                    self.query.clear();
                    self.rebuild();
                    self.say(format!("miniaturas em {n}%"));
                }
                _ => self.say("uso: :scale 50..200"),
            },
            ":setfolder" | ":sf" => {
                let p = paths::expand(&arg);
                if arg.is_empty() || !p.is_dir() {
                    self.say("pasta não encontrada — use :setfolder /caminho (Tab completa)");
                } else {
                    let shown = arg.clone();
                    match Settings::load().and_then(|mut s| {
                        s.theme.wallpaper_dir = shown.clone();
                        s.save()
                    }) {
                        Ok(()) => {
                            self.folder = p.clone();
                            self.items = scan(&p);
                            self.thumbs.clear();
                            self.requested.clear();
                            self.pool.clear();
                            self.query.clear();
                            self.filter = Filter::All;
                            self.sel = 0;
                            self.scroll = 0.0;
                            self.scroll_target = 0.0;
                            self.rebuild();
                            self.say(format!("pasta: {shown} ({} itens)", self.items.len()));
                        }
                        Err(e) => self.say(format!("não consegui salvar: {e}")),
                    }
                }
            }
            ":playlist" | ":pl" => match arg.as_str() {
                "stop" | "clear" | "c" => {
                    let mut p = read_playlist();
                    p.active = false;
                    write_playlist(&p);
                    self.query.clear();
                    self.say("playlist parada");
                }
                _ => {
                    let m = arg.parse::<u32>().unwrap_or(30);
                    self.start_playlist(m, false);
                }
            },
            ":playlistshuffle" | ":pls" => {
                let m = arg.parse::<u32>().unwrap_or(30);
                self.start_playlist(m, true);
            }
            ":clear" => {
                self.marks.clear();
                self.query.clear();
                self.dirty = true;
                self.say("marcas removidas");
            }
            ":reload" => {
                self.items = scan(&self.folder);
                self.thumbs.clear();
                self.requested.clear();
                self.pool.clear();
                self.query.clear();
                self.rebuild();
                self.say(format!("{} itens", self.items.len()));
            }
            _ => self.say(format!("comando desconhecido: {cmd} — :help lista todos")),
        }
        if !self.help && cmd != ":setfolder" && cmd != ":sf" {
            self.query.clear();
        }
        if cmd == ":setfolder" || cmd == ":sf" {
            self.query.clear();
        }
        self.suggestions();
        self.dirty = true;
    }

    fn apply_selected(&mut self) {
        if let Some(&i) = self.view.get(self.sel) {
            self.action = Some(Action::Set(self.items[i].path.clone()));
            self.quit = true;
        }
    }

    fn key(&mut self, kc: u32, press: bool) {
        let code = xkb::Keycode::new(kc);
        if press {
            use xkbcommon::xkb::keysyms as k;
            let sym = self.xstate.key_get_one_sym(code);
            let mut utf8 = self.xstate.key_get_utf8(code);
            let mut composing = false;
            if let Some(c) = &mut self.compose {
                c.feed(sym);
                match c.status() {
                    xkb::compose::Status::Composing | xkb::compose::Status::Cancelled => {
                        composing = true;
                        utf8.clear();
                        if c.status() == xkb::compose::Status::Cancelled {
                            c.reset();
                        }
                    }
                    xkb::compose::Status::Composed => {
                        utf8 = c.utf8().unwrap_or_default();
                        c.reset();
                    }
                    xkb::compose::Status::Nothing => {}
                }
            }
            let ctrl = self.xstate.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
            let shift = self.xstate.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE);
            if !composing {
                let cols = self.cols();
                let n = self.view.len();
                let mv = |s: &mut Self, to: usize| {
                    s.sel = to.min(n.saturating_sub(1));
                    s.ensure_visible(false);
                    s.request_visible();
                    s.dirty = true;
                };
                match sym.raw() {
                    k::KEY_Escape => {
                        if self.help {
                            self.help = false;
                        } else if !self.sug.is_empty() {
                            self.sug.clear();
                        } else if !self.query.is_empty() {
                            self.query.clear();
                            self.rebuild();
                        } else {
                            self.quit = true;
                        }
                    }
                    k::KEY_Return | k::KEY_KP_Enter => {
                        if self.help {
                            self.help = false;
                        } else if self.query.starts_with(':') {
                            let q = self.query.clone();
                            match self.sug.get(self.sug_sel).cloned() {
                                // caminho: completa a pasta e continua digitando
                                Some((c, _)) if c != q && c.ends_with('/') => {
                                    self.query = c;
                                    self.suggestions();
                                }
                                // comando que precisa de argumento: completa e espera
                                Some((c, _)) if c != q && !q.contains(' ') && takes_arg(&c) => {
                                    self.query = format!("{c} ");
                                    self.suggestions();
                                }
                                // comando completo sugerido: executa
                                Some((c, _)) if c != q && !q.contains(' ') => self.command(&c),
                                Some((c, _)) if c != q && q.starts_with(":sort ") => self.command(&c),
                                _ => self.command(&q),
                            }
                        } else if shift {
                            self.start_playlist(30, false);
                        } else {
                            self.apply_selected();
                        }
                    }
                    k::KEY_Tab => {
                        if let Some((c, _)) = self.sug.get(self.sug_sel).cloned() {
                            self.query = if c.ends_with('/') || c.contains(' ') || !takes_arg(&c) { c } else { format!("{c} ") };
                            self.suggestions();
                        }
                    }
                    k::KEY_Up => {
                        if !self.sug.is_empty() {
                            self.sug_sel = self.sug_sel.saturating_sub(1);
                        } else {
                            mv(self, self.sel.saturating_sub(cols));
                        }
                    }
                    k::KEY_Down => {
                        if !self.sug.is_empty() {
                            self.sug_sel = (self.sug_sel + 1).min(self.sug.len() - 1);
                        } else {
                            mv(self, self.sel + cols);
                        }
                    }
                    k::KEY_Left => mv(self, self.sel.saturating_sub(1)),
                    k::KEY_Right => mv(self, self.sel + 1),
                    k::KEY_Home => mv(self, 0),
                    k::KEY_End => mv(self, n.saturating_sub(1)),
                    k::KEY_Page_Up => mv(self, self.sel.saturating_sub(cols * 3)),
                    k::KEY_Page_Down => mv(self, self.sel + cols * 3),
                    k::KEY_BackSpace => {
                        self.query.pop();
                        self.rebuild();
                        self.suggestions();
                    }
                    k::KEY_u | k::KEY_U if ctrl => {
                        self.query.clear();
                        self.rebuild();
                        self.suggestions();
                    }
                    _ => {
                        if !ctrl && !utf8.is_empty() && !utf8.chars().any(|c| c.is_control()) {
                            self.query.push_str(&utf8);
                            self.rebuild();
                            self.suggestions();
                        }
                    }
                }
            }
            self.dirty = true;
        }
        self.xstate.update_key(code, if press { xkb::KeyDirection::Down } else { xkb::KeyDirection::Up });
    }

    fn hit(&self, x: f64, y: f64) -> Option<usize> {
        let (cw, ch) = self.cell();
        let (gx, gy) = (x - 24.0, y - self.grid_top() + self.scroll);
        if gx < 0.0 || gy < 0.0 {
            return None;
        }
        let (col, row) = ((gx / (cw + 14.0)) as usize, (gy / (ch + 14.0)) as usize);
        let (fx, fy) = (gx - col as f64 * (cw + 14.0), gy - row as f64 * (ch + 14.0));
        if col >= self.cols() || fx > cw || fy > ch || y < self.grid_top() {
            return None;
        }
        let i = row * self.cols() + col;
        (i < self.view.len()).then_some(i)
    }

    fn click(&mut self, x: f64, y: f64, shift: bool) {
        if let Some(i) = self.hit(x, y) {
            self.sel = i;
            self.dirty = true;
            if shift {
                self.mark_toggle(i);
                return;
            }
            let dbl = self.last_click.0.elapsed() < Duration::from_millis(420) && self.last_click.1 == i;
            self.last_click = (Instant::now(), i);
            if dbl {
                self.apply_selected();
            }
        }
    }

    // ───────────────────────── desenho ─────────────────────────
    fn draw(&mut self) {
        let (w, h) = (self.w as f64, self.h as f64);
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        let font = self.font.clone();
        cr.set_source_rgb(p.bg[0], p.bg[1], p.bg[2]);
        let _ = cr.paint();
        // cabeçalho: campo de busca/comandos
        rrect(&cr, 24.0, 20.0, w - 48.0, 52.0, 16.0);
        cr.set_source_rgb(p.surface[0], p.surface[1], p.surface[2]);
        let _ = cr.fill();
        text_at(&cr, "󰸉", "Symbols Nerd Font Mono", 44.0, 33.0, 22.0, p.primary, 1.0, false, Anchor::Left, false);
        let cmd_mode = self.query.starts_with(':');
        if self.query.is_empty() {
            text_at(&cr, "digite para filtrar  ·  ':' para comandos (:help)", &font, 80.0, 34.0, 17.0, p.outline, 1.0, false, Anchor::Left, false);
        } else {
            text_at(&cr, &self.query, &font, 80.0, 34.0, 18.0, if cmd_mode { p.primary } else { p.text }, 1.0, cmd_mode, Anchor::Left, false);
            let qw = layout(&cr, &self.query, &font, 18.0, cmd_mode).pixel_size().0 as f64;
            cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
            cr.rectangle(82.0 + qw, 32.0, 2.0, 24.0);
            let _ = cr.fill();
        }
        let ftxt = match self.filter {
            Filter::All => "todos",
            Filter::Static => "imagens",
            Filter::Dynamic => "vídeos",
            Filter::Favs => "favoritos",
        };
        let info = format!("{} itens · {} · {}", self.view.len(), ftxt, match self.prefs.sort.as_str() { "recent" => "recentes", "size" => "tamanho", _ => "nome" });
        text_at(&cr, &info, &font, w - 44.0, 36.0, 14.0, p.subtext, 1.0, false, Anchor::Right, false);
        // linha de status / dicas
        let hint = match &self.status {
            Some((m, t)) if t.elapsed() < Duration::from_secs(4) => m.clone(),
            _ => {
                let pl = if self.marks.is_empty() { String::new() } else { format!("  ·  {} marcados (Shift+Enter inicia a playlist)", self.marks.len()) };
                format!("Enter aplica  ·  duplo clique aplica  ·  Shift+clique marca  ·  ':' comandos{pl}  ·  pasta: {}", tilde(&self.folder))
            }
        };
        text_at(&cr, &hint, &font, 30.0, 84.0, 14.0, p.subtext, 1.0, false, Anchor::Left, false);
        // grade
        cr.save().ok();
        cr.rectangle(0.0, self.grid_top(), w, h - self.grid_top());
        cr.clip();
        let (cw, ch) = self.cell();
        let cols = self.cols();
        for (vi, &ii) in self.view.iter().enumerate() {
            let (col, row) = (vi % cols, vi / cols);
            let x = 24.0 + col as f64 * (cw + 14.0);
            let y = self.grid_top() + row as f64 * (ch + 14.0) - self.scroll;
            if y + ch < self.grid_top() || y > h {
                continue;
            }
            let it = &self.items[ii];
            let selected = vi == self.sel;
            rrect(&cr, x, y, cw, ch, 18.0);
            let bgc = if selected { p.surface_hi } else { p.surface };
            cr.set_source_rgb(bgc[0], bgc[1], bgc[2]);
            let _ = cr.fill_preserve();
            if selected {
                cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
                cr.set_line_width(2.5);
                let _ = cr.stroke();
            } else {
                cr.new_path();
            }
            // miniatura
            let (tx, ty, tsz) = (x + 8.0, y + 8.0, cw - 16.0);
            cr.save().ok();
            rrect(&cr, tx, ty, tsz, tsz, 12.0);
            cr.clip();
            if let Some(t) = self.thumbs.get(&it.path) {
                cr.translate(tx, ty);
                let k = tsz / THUMB as f64;
                cr.scale(k, k);
                let _ = cr.set_source_surface(t, 0.0, 0.0);
                let _ = cr.paint();
            } else {
                cr.set_source_rgb(p.surface_hi[0], p.surface_hi[1], p.surface_hi[2]);
                let _ = cr.paint();
            }
            cr.restore().ok();
            // selos
            if it.video {
                rrect(&cr, tx + 6.0, ty + tsz - 28.0, 28.0, 22.0, 8.0);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
                let _ = cr.fill();
                text_at(&cr, "▶", &font, tx + 20.0, ty + tsz - 27.0, 13.0, [1.0, 1.0, 1.0], 1.0, false, Anchor::Center, false);
            }
            if self.is_fav(&it.path) {
                text_at(&cr, "★", &font, tx + tsz - 8.0, ty + 4.0, 20.0, [1.0, 0.85, 0.3], 1.0, false, Anchor::Right, true);
            }
            if self.current.as_deref() == Some(it.path.as_path()) {
                rrect(&cr, tx + tsz - 62.0, ty + tsz - 28.0, 56.0, 22.0, 8.0);
                cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
                let _ = cr.fill();
                text_at(&cr, "atual", &font, tx + tsz - 34.0, ty + tsz - 27.0, 13.0, p.on_primary, 1.0, true, Anchor::Center, false);
            }
            if let Some(n) = self.marks.iter().position(|m| *m == it.path) {
                cr.new_path();
                cr.arc(tx + 18.0, ty + 18.0, 14.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
                let _ = cr.fill();
                text_at(&cr, &(n + 1).to_string(), &font, tx + 18.0, ty + 9.0, 15.0, p.on_primary, 1.0, true, Anchor::Center, false);
            }
            // nome
            let l = layout(&cr, &it.name, &font, 14.0, false);
            l.set_width(((cw - 16.0) * pango::SCALE as f64) as i32);
            l.set_ellipsize(pango::EllipsizeMode::End);
            l.set_alignment(pango::Alignment::Center);
            let col = if selected { p.text } else { p.subtext };
            cr.set_source_rgb(col[0], col[1], col[2]);
            cr.move_to(x + 8.0, y + 8.0 + tsz + 6.0);
            pangocairo::functions::show_layout(&cr, &l);
        }
        if self.view.is_empty() {
            text_at(&cr, "nenhum wallpaper aqui — use :setfolder para trocar de pasta", &font, w / 2.0, self.grid_top() + 80.0, 18.0, p.outline, 1.0, false, Anchor::Center, false);
        }
        cr.restore().ok();
        // barra de rolagem
        if self.max_scroll() > 0.0 {
            let tot = self.max_scroll() + self.view_h();
            let bh = (self.view_h() / tot * self.view_h()).max(30.0);
            let by = self.grid_top() + self.scroll / self.max_scroll() * (self.view_h() - bh);
            rrect(&cr, w - 10.0, by, 4.0, bh, 2.0);
            cr.set_source_rgba(p.outline[0], p.outline[1], p.outline[2], 0.7);
            let _ = cr.fill();
        }
        // sugestões
        if !self.sug.is_empty() {
            let rh = 34.0;
            let bh = self.sug.len() as f64 * rh + 12.0;
            rrect(&cr, 24.0, 76.0, w - 48.0, bh, 14.0);
            cr.set_source_rgb(p.surface_hi[0], p.surface_hi[1], p.surface_hi[2]);
            let _ = cr.fill_preserve();
            cr.set_source_rgb(p.outline[0], p.outline[1], p.outline[2]);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            for (i, (c, d)) in self.sug.iter().enumerate() {
                let y = 82.0 + i as f64 * rh;
                if i == self.sug_sel {
                    rrect(&cr, 32.0, y, w - 64.0, rh - 4.0, 10.0);
                    cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
                    let _ = cr.fill();
                }
                let (c1, c2) = if i == self.sug_sel { (p.on_primary, p.on_primary) } else { (p.text, p.subtext) };
                text_at(&cr, c, &font, 46.0, y + 5.0, 16.0, c1, 1.0, true, Anchor::Left, false);
                text_at(&cr, d, &font, w - 46.0, y + 6.0, 14.0, c2, 1.0, false, Anchor::Right, false);
            }
        }
        // ajuda
        if self.help {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
            let _ = cr.paint();
            let (pw, ph) = (760.0, 560.0);
            let (px, py) = ((w - pw) / 2.0, (h - ph) / 2.0);
            rrect(&cr, px, py, pw, ph, 22.0);
            cr.set_source_rgb(p.surface[0], p.surface[1], p.surface[2]);
            let _ = cr.fill_preserve();
            cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
            text_at(&cr, "Comandos", &font, px + 28.0, py + 20.0, 22.0, p.primary, 1.0, true, Anchor::Left, false);
            text_at(&cr, "Esc / Enter fecha", &font, px + pw - 28.0, py + 26.0, 14.0, p.subtext, 1.0, false, Anchor::Right, false);
            for (i, (c, d)) in COMMANDS.iter().enumerate() {
                let y = py + 66.0 + i as f64 * 25.0;
                text_at(&cr, c, &font, px + 28.0, y, 15.0, p.text, 1.0, true, Anchor::Left, false);
                text_at(&cr, d, &font, px + 250.0, y, 14.0, p.subtext, 1.0, false, Anchor::Left, false);
            }
        }
        drop(cr);
        self.dirty = false;
    }

    fn present(&mut self) -> Result<()> {
        self.frame.flush();
        let stride = self.frame.stride() as usize;
        let data = self.frame.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
        let row = self.w as usize * 4;
        let maxlen = self.conn.maximum_request_bytes().saturating_sub(64);
        let per = (maxlen / row).max(1);
        let depth = self.conn.setup().roots[0].root_depth;
        let mut y = 0usize;
        while y < self.h as usize {
            let n = per.min(self.h as usize - y);
            let mut buf = Vec::with_capacity(n * row);
            for i in 0..n {
                buf.extend_from_slice(&data[(y + i) * stride..(y + i) * stride + row]);
            }
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.win, self.gc, self.w as u16, n as u16, 0, y as i16, 0, depth, &buf)?;
            y += n;
        }
        self.conn.flush()?;
        Ok(())
    }
}

/// Caminho com a pasta pessoal abreviada para `~`.
fn tilde(p: &Path) -> String {
    match dirs::home_dir() {
        Some(h) => match p.strip_prefix(&h) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => p.display().to_string(),
        },
        None => p.display().to_string(),
    }
}

fn takes_arg(c: &str) -> bool {
    matches!(c, ":setfolder" | ":sf" | ":scale" | ":playlist" | ":pl" | ":playlistshuffle" | ":pls" | ":sort")
}

fn pid_file() -> PathBuf {
    PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-picker.pid")
}

/// Abre o seletor; se já estiver aberto, fecha (a mesma tecla abre e fecha).
pub fn run(s: &Settings) -> Result<()> {
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if std::path::Path::new(&format!("/proc/{pid}")).exists() && std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false) && pid != std::process::id() as i32 {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            return Ok(());
        }
    }
    std::fs::write(pid_file(), std::process::id().to_string())?;
    let r = run_inner(s);
    let _ = std::fs::remove_file(pid_file());
    let action = match r? {
        Some(a) => a,
        None => return Ok(()),
    };
    // a janela já fechou: agora sim troca (a dissolução precisa do fundo à vista)
    match action {
        Action::Set(p) => {
            let rep = apply::change_wallpaper(s, &p.display().to_string())?;
            println!("paleta: {} | {} arquivo(s) alterado(s)", rep.palette_name, rep.changed.len());
        }
        Action::Random(f) => {
            let prefs: Prefs = std::fs::read_to_string(prefs_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let dir = paths::expand(&Settings::load().map(|s| s.theme.wallpaper_dir).unwrap_or_else(|_| s.theme.wallpaper_dir.clone()));
            let pool: Vec<Item> = scan(&dir).into_iter().filter(|i| match f {
                Filter::Static => !i.video,
                Filter::Favs => prefs.favs.iter().any(|x| Path::new(x) == i.path),
                _ => true,
            }).collect();
            if pool.is_empty() {
                bail!("nenhum item para sortear");
            }
            let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize ^ d.as_secs() as usize).unwrap_or(0);
            let cur = std::fs::read_to_string(paths::wallpaper_state()).unwrap_or_default();
            let cand: Vec<&Item> = pool.iter().filter(|i| pool.len() < 2 || i.path.display().to_string() != cur.trim()).collect();
            apply::change_wallpaper(s, &cand[n % cand.len()].path.display().to_string())?;
        }
        Action::Playlist => {
            apply::start_slideshow();
            let pl = read_playlist();
            if let Some(first) = pl.items.first() {
                let mut pl2 = pl.clone();
                pl2.idx = 1;
                write_playlist(&pl2);
                apply::change_wallpaper(s, first)?;
            }
        }
    }
    Ok(())
}

fn run_inner(s: &Settings) -> Result<Option<Action>> {
    let (conn, sn) = RustConnection::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    // monitor principal
    let (mut mx, mut my, mut mw, mut mh) = (0i32, 0i32, screen.width_in_pixels as u32, screen.height_in_pixels as u32);
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            if let Some(m) = r.monitors.iter().find(|m| m.primary).or(r.monitors.first()) {
                (mx, my, mw, mh) = (m.x as i32, m.y as i32, m.width as u32, m.height as u32);
            }
        }
    }
    let w = (mw as f64 * 0.62).clamp(760.0, 1280.0) as u32;
    let h = (mh as f64 * 0.78).clamp(520.0, 860.0) as u32;
    let (px, py) = (mx + ((mw - w) / 2) as i32, my + ((mh - h) / 2) as i32);

    let (pal_map, _) = palette::resolve(s)?;
    let pal = Pal {
        bg: rgb(&pal_map, "bg", "#181825"),
        surface: rgb(&pal_map, "surface", "#313244"),
        surface_hi: rgb(&pal_map, "surface_hi", "#45475a"),
        text: rgb(&pal_map, "text", "#cdd6f4"),
        subtext: rgb(&pal_map, "subtext", "#a6adc8"),
        primary: rgb(&pal_map, "primary", "#cba6f7"),
        on_primary: rgb(&pal_map, "on_primary", "#181825"),
        outline: rgb(&pal_map, "outline", "#6c7086"),
    };
    let win = conn.generate_id()?;
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, win, root, px as i16, py as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION | EventMask::EXPOSURE))?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-picker\0SerpPicker\0")?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    conn.map_window(win)?;
    conn.flush()?;
    // teclado e mouse (o mouse permite detectar o clique fora da janela)
    let mut got = false;
    for _ in 0..100 {
        if conn.grab_keyboard(false, win, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?.reply()?.status == GrabStatus::SUCCESS {
            got = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !got {
        bail!("não consegui capturar o teclado (outro programa está com ele?)");
    }
    let _ = conn.grab_pointer(true, win, EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, x11rb::NONE, x11rb::CURRENT_TIME)?.reply();

    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let kn = kb_names();
    let keymap = xkb::Keymap::new_from_names(&ctx, &kn.rules, &kn.model, &kn.layout, &kn.variant, if kn.options.is_empty() { None } else { Some(kn.options.clone()) }, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .or_else(|| xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS))
        .context("não consegui montar o mapa de teclas")?;
    let xstate = xkb::State::new(&keymap);
    let locale = std::env::var("LC_ALL").or_else(|_| std::env::var("LC_CTYPE")).or_else(|_| std::env::var("LANG")).unwrap_or_else(|_| "C".into());
    let compose = xkb::compose::Table::new_from_locale(&ctx, std::ffi::OsStr::new(&locale), xkb::compose::COMPILE_NO_FLAGS).ok().map(|t| xkb::compose::State::new(&t, xkb::compose::STATE_NO_FLAGS));

    let prefs: Prefs = std::fs::read_to_string(prefs_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let folder = paths::expand(&s.theme.wallpaper_dir);
    let items = scan(&folder);
    let current = std::fs::read_to_string(paths::wallpaper_state()).ok().map(|t| PathBuf::from(t.trim()));
    let mut app = App {
        conn,
        win,
        gc,
        w,
        h,
        frame: ImageSurface::create(Format::Rgb24, w as i32, h as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        folder,
        items,
        view: vec![],
        sel: 0,
        scroll: 0.0,
        scroll_target: 0.0,
        query: String::new(),
        filter: Filter::All,
        prefs,
        marks: vec![],
        thumbs: HashMap::new(),
        requested: HashSet::new(),
        pool: Pool::new(std::thread::available_parallelism().map(|n| n.get().clamp(2, 8)).unwrap_or(4)),
        status: None,
        help: false,
        sug: vec![],
        sug_sel: 0,
        xstate,
        compose,
        last_click: (Instant::now() - Duration::from_secs(10), usize::MAX),
        current: current.clone(),
        action: None,
        quit: false,
        dirty: true,
    };
    app.rebuild();
    // começa no wallpaper atual
    if let Some(cur) = &current {
        if let Some(pos) = app.view.iter().position(|&i| &app.items[i].path == cur) {
            app.sel = pos;
            app.ensure_visible(true);
            app.scroll = app.scroll_target;
            app.request_visible();
        }
    }
    let mut last = Instant::now();
    let mut mouse_moved_at = Instant::now();
    loop {
        while let Some(ev) = app.conn.poll_for_event()? {
            match ev {
                Event::KeyPress(e) => app.key(e.detail as u32, true),
                Event::KeyRelease(e) => app.key(e.detail as u32, false),
                Event::ButtonPress(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if x < 0.0 || y < 0.0 || x > w as f64 || y > h as f64 {
                        app.quit = true;
                        continue;
                    }
                    let shift = u16::from(e.state) & 1 != 0;
                    match e.detail {
                        1 => {
                            if app.help {
                                app.help = false;
                                app.dirty = true;
                            } else {
                                app.click(x, y, shift);
                            }
                        }
                        4 => {
                            app.scroll_target = (app.scroll_target - 110.0).clamp(0.0, app.max_scroll());
                            app.request_visible();
                        }
                        5 => {
                            app.scroll_target = (app.scroll_target + 110.0).clamp(0.0, app.max_scroll());
                            app.request_visible();
                        }
                        _ => {}
                    }
                }
                Event::MotionNotify(e) => {
                    if mouse_moved_at.elapsed() > Duration::from_millis(16) {
                        mouse_moved_at = Instant::now();
                        if let Some(i) = app.hit(e.event_x as f64, e.event_y as f64) {
                            if i != app.sel && !app.help {
                                app.sel = i;
                                app.dirty = true;
                            }
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        app.pump_thumbs();
        if (app.scroll - app.scroll_target).abs() > 0.4 {
            let dt = last.elapsed().as_secs_f64().min(0.05);
            app.scroll += (app.scroll_target - app.scroll) * (1.0 - (-dt * 16.0).exp());
            app.dirty = true;
        } else if app.scroll != app.scroll_target {
            app.scroll = app.scroll_target;
            app.dirty = true;
        }
        last = Instant::now();
        if app.status.as_ref().is_some_and(|(_, t)| t.elapsed() > Duration::from_secs(4) && t.elapsed() < Duration::from_millis(4100)) {
            app.dirty = true;
        }
        if app.quit {
            break;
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
    Ok(app.action.take())
}
