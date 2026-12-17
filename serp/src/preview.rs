// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Previews com imagem (fonte e wallpaper), renderizados em uma thread de fundo.
use crate::{config::Settings, palette, paths};
use anyhow::{Context, Result, bail};
use image::DynamicImage;
use ratatui::{Frame, layout::Rect};
use ratatui_image::{FontSize, Resize, StatefulImage, picker::{Picker, ProtocolType}, protocol::StatefulProtocol};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};

pub enum Slot {
    Ready { proto: Box<StatefulProtocol>, palette: Option<palette::Palette> },
    Failed(String),
}

enum Req {
    Font { key: String, family: String, bg: String, fg: String, accent: String },
    Wall { key: String, path: String, settings: Box<Settings> },
}

enum Resp {
    Done { key: String, img: DynamicImage, palette: Option<palette::Palette> },
    Failed { key: String, msg: String },
    Skipped(String),
}

pub struct Previews {
    picker: Picker,
    tx: Sender<Req>,
    rx: Receiver<Resp>,
    slots: HashMap<String, Slot>,
    pending: HashSet<String>,
    icons: HashMap<String, bool>,
}

impl Previews {
    /// Chamar depois de `ratatui::init()`.
    pub fn new() -> Self {
        let picker = make_picker();
        let (tx, rx_req) = channel::<Req>();
        let (tx_resp, rx) = channel::<Resp>();
        std::thread::spawn(move || {
            while let Ok(mut req) = rx_req.recv() {
                // se o usuário já passou para outro item, pula os antigos
                while let Ok(newer) = rx_req.try_recv() {
                    let _ = tx_resp.send(Resp::Skipped(req_key(&req).to_string()));
                    req = newer;
                }
                let key = req_key(&req).to_string();
                let out = match req {
                    Req::Font { family, bg, fg, accent, .. } => render_font(&family, &bg, &fg, &accent).map(|i| (i, None)),
                    Req::Wall { path, settings, .. } => render_wall(&path, &settings),
                };
                let _ = tx_resp.send(match out {
                    Ok((img, palette)) => Resp::Done { key, img, palette },
                    Err(e) => Resp::Failed { key, msg: format!("{e:#}") },
                });
            }
        });
        Self { picker, tx, rx, slots: HashMap::new(), pending: HashSet::new(), icons: HashMap::new() }
    }

    /// Sem protocolo gráfico (halfblocks) texto renderizado vira ruído; fotos continuam ok.
    pub fn graphics(&self) -> bool {
        !matches!(self.picker.protocol_type(), ProtocolType::Halfblocks)
    }

    pub fn protocol_name(&self) -> String {
        format!("{:?}", self.picker.protocol_type())
    }

    /// Recebe resultados prontos. Devolve true se algo mudou (precisa redesenhar).
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(r) = self.rx.try_recv() {
            changed = true;
            match r {
                Resp::Done { key, img, palette } => {
                    self.pending.remove(&key);
                    let proto = Box::new(self.picker.new_resize_protocol(img));
                    self.slots.insert(key, Slot::Ready { proto, palette });
                }
                Resp::Failed { key, msg } => {
                    self.pending.remove(&key);
                    self.slots.insert(key, Slot::Failed(msg));
                }
                Resp::Skipped(key) => {
                    self.pending.remove(&key);
                }
            }
        }
        changed
    }

    pub fn font_key(family: &str) -> String {
        format!("font:{family}")
    }
    pub fn wall_key(path: &str) -> String {
        format!("wall:{path}")
    }

    /// A fonte tem os glifos de ícone (Nerd Font) usados pela barra? Cacheado por família.
    pub fn has_icons(&mut self, family: &str) -> bool {
        if let Some(v) = self.icons.get(family) {
            return *v;
        }
        let ok = Command::new("fc-list")
            .args(["-f", "%{family}\n", &format!(":family={}:charset=f0599", fc_escape(family))])
            .output()
            .map(|o| !o.stdout.is_empty())
            .unwrap_or(false);
        self.icons.insert(family.to_string(), ok);
        ok
    }

    pub fn request_font(&mut self, family: &str, bg: &str, fg: &str, accent: &str) {
        let key = Self::font_key(family);
        if self.slots.contains_key(&key) || !self.pending.insert(key.clone()) {
            return;
        }
        let _ = self.tx.send(Req::Font { key, family: family.into(), bg: bg.into(), fg: fg.into(), accent: accent.into() });
    }

    pub fn request_wall(&mut self, path: &str, s: &Settings) {
        let key = Self::wall_key(path);
        if self.slots.contains_key(&key) || !self.pending.insert(key.clone()) {
            return;
        }
        let _ = self.tx.send(Req::Wall { key, path: path.into(), settings: Box::new(s.clone()) });
    }

    pub fn slot(&self, key: &str) -> Option<&Slot> {
        self.slots.get(key)
    }

    pub fn is_pending(&self, key: &str) -> bool {
        self.pending.contains(key)
    }

    /// A Nori (PNG de generated/) em resolução total, quando o terminal tem protocolo gráfico (kitty/ghostty). False = use o plano B.
    pub fn mascot(&mut self, f: &mut Frame, area: Rect, file: &str) -> bool {
        if !self.graphics() {
            return false;
        }
        let key = format!("mascot:{file}");
        if !self.slots.contains_key(&key) {
            let Ok(img) = image::open(paths::root().join("generated").join(file)) else { return false };
            let proto = Box::new(self.picker.new_resize_protocol(img));
            self.slots.insert(key.clone(), Slot::Ready { proto, palette: None });
        }
        self.render(f, area, &key)
    }

    /// Desenha a imagem em cache; false se ainda não existir.
    pub fn render(&mut self, f: &mut Frame, area: Rect, key: &str) -> bool {
        match self.slots.get_mut(key) {
            Some(Slot::Ready { proto, .. }) => {
                f.render_stateful_widget(StatefulImage::<StatefulProtocol>::default().resize(Resize::Scale(None)), area, proto.as_mut());
                true
            }
            _ => false,
        }
    }
}

fn req_key(r: &Req) -> &str {
    match r {
        Req::Font { key, .. } | Req::Wall { key, .. } => key,
    }
}

// ── fonte ───────────────────────────────────────────────────────────────────

fn fc_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('-', "\\-").replace(':', "\\:").replace(',', "\\,")
}

/// Caminho do arquivo da variante "Regular" da família.
pub fn font_file(family: &str) -> Result<String> {
    let out = Command::new("fc-list").args(["-f", "%{file}\t%{style}\n", &format!(":family={}", fc_escape(family))]).output().context("fc-list")?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let rows: Vec<(&str, &str)> = text.lines().filter_map(|l| l.split_once('\t')).collect();
    let ok = |f: &str| f.ends_with(".ttf") || f.ends_with(".otf") || f.ends_with(".ttc");
    rows.iter()
        .find(|(f, st)| ok(f) && (st.contains("Regular") || st.contains("Book")))
        .or_else(|| rows.iter().find(|(f, _)| ok(f)))
        .map(|(f, _)| f.to_string())
        .with_context(|| format!("arquivo da fonte '{family}' não encontrado"))
}

fn render_font(family: &str, bg: &str, fg: &str, accent: &str) -> Result<DynamicImage> {
    let file = font_file(family)?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ("v2-pango", family, bg, fg, accent).hash(&mut h);
    let dir = paths::cache_dir().join("fontprev");
    std::fs::create_dir_all(&dir)?;
    let out = dir.join(format!("{:016x}.png", h.finish()));
    if !out.exists() {
        // Pango (HarfBuzz) aplica as ligaduras de verdade; o `label:` do ImageMagick não.
        // o ImageMagick decodifica as entidades uma vez antes de entregar ao Pango: escapa duas vezes
        let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('&', "&amp;");
        let fam = esc(family);
        let sample = "fn main() { let ok = a != b && c >= d; }\nlet f = (x) => x -> y <= z;  // => -> != === >=\nif a === b || c !== d { <div/> }\nThe quick brown fox 0123456789  {} [] :: ~/.config\nAção, coração, ênfase, ü, ñ";
        let title = format!("<span font_family=\"{fam}\" size=\"40pt\" foreground=\"{accent}\">{fam}</span>");
        let body = format!("<span font_family=\"{fam}\" size=\"21pt\" foreground=\"{fg}\">{}</span>", esc(sample));
        let st = Command::new(crate::paths::magick())
            .args(["-background", bg, &format!("pango:{title}"), &format!("pango:{body}"), "-gravity", "West", "-append", "-bordercolor", bg, "-border", "28"])
            .arg(&out)
            .output();
        let pango_ok = st.as_ref().map(|o| o.status.success()).unwrap_or(false) && out.exists();
        if !pango_ok {
            let body = "The quick brown fox jumps over\nthe lazy dog  0123456789\n{} [] () <> => != -> :: ~/.config\nAção, coração, ênfase, ü, ñ";
            let st = Command::new(crate::paths::magick())
                .args(["-background", bg, "-font", &file, "-fill", accent, "-pointsize", "44", &format!("label:{family}"), "(", "-fill", fg, "-pointsize", "26", &format!("label:{body}"), ")", "-gravity", "West", "-append", "-bordercolor", bg, "-border", "28"])
                .arg(&out)
                .output()
                .context("não consegui executar o magick (ImageMagick instalado?)")?;
            if !st.status.success() {
                bail!("magick falhou: {}", String::from_utf8_lossy(&st.stderr).lines().next().unwrap_or(""));
            }
        }
    }
    Ok(image::open(&out)?)
}

// ── wallpaper ───────────────────────────────────────────────────────────────

fn render_wall(path: &str, s: &Settings) -> Result<(DynamicImage, Option<palette::Palette>)> {
    let img = match image::open(path) {
        Ok(i) => i.thumbnail(800, 450),
        Err(_) => {
            // formatos que a crate image não abre: usa o ImageMagick
            let out = Command::new(crate::paths::magick()).arg(format!("{path}[0]")).args(["-thumbnail", "800x450", "png:-"]).output().context("magick")?;
            if !out.status.success() {
                bail!("não consegui abrir {path}");
            }
            image::load_from_memory(&out.stdout)?
        }
    };
    let pal = palette::from_matugen(path, s).ok();
    Ok((img, pal))
}

/// Escolhe o protocolo de imagem SEM consultar o terminal pelo stdin: a consulta da crate deixa uma
/// thread lendo o stdin quando o terminal não responde a tempo, e ela engole a próxima tecla.
/// ghostty/kitty (fora do tmux) usam o protocolo kitty, com o tamanho da célula vindo do ioctl.
/// Qualquer outro terminal usa halfblocks, que funciona em todos.
#[allow(deprecated)] // from_fontsize é a única forma de criar o Picker sem ler o stdin
fn make_picker() -> Picker {
    let env = |k: &str| std::env::var(k).map(|v| !v.is_empty()).unwrap_or(false);
    let in_tmux = env("TMUX");
    let kitty_like = env("KITTY_WINDOW_ID") || env("GHOSTTY_RESOURCES_DIR") || std::env::var("TERM_PROGRAM").map(|t| t == "ghostty").unwrap_or(false) || std::env::var("TERM").map(|t| t.contains("kitty") || t.contains("ghostty")).unwrap_or(false);
    if kitty_like && !in_tmux {
        if let Ok(ws) = ratatui::crossterm::terminal::window_size() {
            if ws.width > 0 && ws.height > 0 && ws.columns > 0 && ws.rows > 0 {
                let fs: FontSize = (ws.width / ws.columns, ws.height / ws.rows).into();
                let mut p = Picker::from_fontsize(fs);
                p.set_protocol_type(ProtocolType::Kitty);
                return p;
            }
        }
    }
    Picker::halfblocks()
}
