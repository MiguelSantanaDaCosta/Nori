// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! `serp fetch` (ou `nori fetch`): o seu "fastfetch", com o logo do Arch girando em 3D feito só de letras e números.
//!
//! O logo é uma nuvem de pontos tirada da forma do símbolo (src/logo_mask.rs), extrudada, girada, projetada com perspectiva e
//! rasterizada com z-buffer em células de terminal; cada célula recebe uma letra ou um algarismo mais "pesado" quanto mais clara
//! a luz naquele ponto. As cores vêm da paleta do tema (generated/palette.json), então o logo muda com o wallpaper.
//! `--once` (ou saída que não é terminal) imprime um quadro só; sem isso gira até uma tecla ser apertada.
use crate::logos::{Mask, Sprite};
use crate::paths;
use anyhow::{Context as _, Result};
use std::io::{IsTerminal, Write};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

type Rgb = [u8; 3];

/// Letras e algarismos, do mais "leve" ao mais "pesado" (quantidade de tinta no desenho do caractere).
const RAMP: &str = "1ilrtvcxzunjfLCJYXUZ7O0QmwpqdbkhaoMW8B";

// ───────────────────────── tema ─────────────────────────
#[derive(Clone, Debug)]
pub struct Theme {
    pub shadow: Rgb,
    pub mid: Rgb,
    pub hi: Rgb,
    pub label: Rgb,
    pub text: Rgb,
    pub sub: Rgb,
    pub swatches: [Rgb; 6],
    pub name: String,
    /// cor do alerta (bateria baixa) e o quanto dela entra no logo (0 a 1)
    pub error: Rgb,
    pub alarm: f64,
}

fn hex(h: &str) -> Rgb {
    let h = h.trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(128);
    [p(0), p(2), p(4)]
}

fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let f = |i: usize| (a[i] as f64 * (1.0 - t) + b[i] as f64 * t).round().clamp(0.0, 255.0) as u8;
    [f(0), f(1), f(2)]
}

impl Theme {
    pub fn from_map(m: &std::collections::BTreeMap<String, String>, name: &str) -> Self {
        let g = |k: &str, d: &str| hex(m.get(k).map(String::as_str).unwrap_or(d));
        let (pr, se, te, tx, bg, er, ol) = (g("primary", "#cba6f7"), g("secondary", "#89b4fa"), g("tertiary", "#a6e3a1"), g("text", "#cdd6f4"), g("bg", "#181825"), g("error", "#f38ba8"), g("outline", "#6c7086"));
        Self {
            shadow: mix(bg, pr, 0.35),
            mid: pr,
            hi: mix(pr, [255, 255, 255], 0.72),
            label: pr,
            text: tx,
            sub: g("subtext", "#a6adc8"),
            swatches: [pr, se, te, er, mix(pr, se, 0.5), ol],
            name: name.to_string(),
            error: er,
            alarm: 0.0,
        }
    }

    /// Lê generated/palette.json (a paleta em uso); sem ele, as cores padrão.
    pub fn load() -> Self {
        let j: Option<serde_json::Value> = std::fs::read_to_string(paths::root().join("generated/palette.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        let (m, name) = match &j {
            Some(j) => (serde_json::from_value(j["colors"].clone()).unwrap_or_default(), j["name"].as_str().unwrap_or("").to_string()),
            None => (Default::default(), String::new()),
        };
        Self::from_map(&m, &name)
    }

    /// b de 0 a 1 → cor do logo (sombra → cor do tema → quase branco nos brilhos).
    fn ramp(&self, b: f64) -> Rgb {
        let b = b.clamp(0.0, 1.0);
        let c = if b < 0.55 { mix(self.shadow, self.mid, b / 0.55) } else { mix(self.mid, self.hi, (b - 0.55) / 0.45) };
        if self.alarm > 0.0 { mix(c, self.error, (self.alarm * 0.85).min(0.85)) } else { c }
    }
}

// ───────────────────────── a nuvem de pontos do logo ─────────────────────────
#[derive(Clone, Copy)]
struct P {
    x: f64,
    y: f64,
    z: f64,
    nx: f64,
    ny: f64,
    nz: f64,
}

const THICK: f64 = 0.20;

/// Um logo pronto para girar: a nuvem de pontos extrudada a partir de uma máscara (`logos.rs`).
pub struct Logo {
    pts: Vec<P>,
    /// versão em cores (blocos de meia altura) que gira como uma moeda; as letras 3D (`pts`) ficam de reserva (terminal sem 24 bits)
    sprite: Option<Sprite>,
    /// o sprite sai em ASCII (letras e algarismos, cores do tema) em vez de blocos coloridos
    ascii: bool,
    fitted: std::sync::Mutex<Option<(usize, Vec<[u8; 4]>)>>,
    pub name: String,
}

impl Logo {
    /// `inflate`: superfície arredondada (como um balão) em vez de um recorte chapado; ganha volume, brilho e covinhas nos buracos.
    pub fn from_mask(m: &Mask, name: &str) -> Self {
        if name != "arch" {
            return Logo::inflated(m, name);
        }
        let (w, h) = (m.w as i32, m.h as i32);
        let on = |x: i32, y: i32| m.at(x, y);
        // 1 unidade do modelo = metade da maior dimensão efetiva (formas largas encolhem para caber na grade)
        let half = (m.h as f64).max(m.w as f64 * 0.85) / 2.0;
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if !on(x, y) {
                    continue;
                }
                let (fx, fy) = ((x as f64 + 0.5 - w as f64 / 2.0) / half, -(y as f64 + 0.5 - h as f64 / 2.0) / half);
                v.push(P { x: fx, y: fy, z: THICK, nx: 0.0, ny: 0.0, nz: 1.0 });
                v.push(P { x: fx, y: fy, z: -THICK, nx: 0.0, ny: 0.0, nz: -1.0 });
                // parede lateral: só nos pixels de borda, com a normal apontando para fora
                let (mut ox, mut oy) = (0.0, 0.0);
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                    if !on(x + dx, y + dy) {
                        ox += dx as f64;
                        oy -= dy as f64;
                    }
                }
                let l = (ox * ox + oy * oy).sqrt();
                if l > 0.0 {
                    let (nx, ny) = (ox / l, oy / l);
                    for k in 0..9 {
                        let z = -THICK + 2.0 * THICK * k as f64 / 8.0;
                        v.push(P { x: fx, y: fy, z, nx, ny, nz: 0.0 });
                    }
                }
            }
        }
        Logo { pts: v, sprite: None, ascii: false, fitted: Default::default(), name: name.to_string() }
    }

    /// Logo "inflado": a altura de cada ponto cresce com a distância até a borda (perfil circular), e a normal vem do relevo.
    fn inflated(m: &Mask, name: &str) -> Self {
        let (w, h) = (m.w as i32, m.h as i32);
        // distância (em pixels) até o pixel vazio mais próximo: duas passadas de chamfer 3-4
        let big = 1.0e6f64;
        let mut d = vec![big; (w * h) as usize];
        let idx = |x: i32, y: i32| (y * w + x) as usize;
        for y in 0..h {
            for x in 0..w {
                if !m.at(x, y) {
                    d[idx(x, y)] = 0.0;
                }
            }
        }
        let relax = |d: &mut Vec<f64>, x: i32, y: i32, dx: i32, dy: i32, c: f64| {
            let (nx, ny) = (x + dx, y + dy);
            // fora da imagem conta como vazio (a forma encosta na borda)
            let nd = if nx < 0 || ny < 0 || nx >= w || ny >= h { 0.0 } else { d[idx(nx, ny)] };
            if nd + c < d[idx(x, y)] {
                d[idx(x, y)] = nd + c;
            }
        };
        for y in 0..h {
            for x in 0..w {
                for (dx, dy, c) in [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, 1.414), (1, -1, 1.414)] {
                    relax(&mut d, x, y, dx, dy, c);
                }
            }
        }
        for y in (0..h).rev() {
            for x in (0..w).rev() {
                for (dx, dy, c) in [(1, 0, 1.0), (0, 1, 1.0), (1, 1, 1.414), (-1, 1, 1.414)] {
                    relax(&mut d, x, y, dx, dy, c);
                }
            }
        }
        const R: f64 = 4.0; // raio do arredondamento, em pixels da máscara
        const T: f64 = 0.27; // espessura máxima (unidades do modelo)
        let half = (m.h as f64).max(m.w as f64 * 0.85) / 2.0;
        let px = 1.0 / half;
        let height = |x: i32, y: i32| -> f64 {
            if !m.at(x, y) {
                return 0.0;
            }
            let u = (d[idx(x, y)] / R).clamp(0.0, 1.0);
            T * (1.0 - (1.0 - u) * (1.0 - u)).max(0.0).sqrt().max(0.06)
        };
        let mut v = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if !m.at(x, y) {
                    continue;
                }
                let z = height(x, y);
                let zx = (height(x + 1, y) - height(x - 1, y)) / (2.0 * px);
                let zy = -(height(x, y + 1) - height(x, y - 1)) / (2.0 * px); // o eixo y do modelo aponta para cima
                let l = (zx * zx + zy * zy + 1.0).sqrt();
                let (fx, fy) = ((x as f64 + 0.5 - w as f64 / 2.0) * px, -(y as f64 + 0.5 - h as f64 / 2.0) * px);
                v.push(P { x: fx, y: fy, z, nx: -zx / l, ny: -zy / l, nz: 1.0 / l });
                v.push(P { x: fx, y: fy, z: -z, nx: -zx / l, ny: -zy / l, nz: -1.0 / l });
            }
        }
        Logo { pts: v, sprite: None, ascii: false, fitted: Default::default(), name: name.to_string() }
    }

    /// `spec`: nori | arch | linux | arquivo | caminho de uma imagem. `style`: auto | cores | letras (veja `logos::STYLES`).
    /// A Nori e as imagens do usuário saem em cores (sprite que gira) no `auto`; o Arch e o pinguim, em letras 3D.
    pub fn load(spec: &str, file: &str, style: &str) -> anyhow::Result<Self> {
        let name = match spec.trim() {
            "" => "nori",
            "tux" => "linux",
            "custom" => "arquivo",
            o if ["nori", "arch", "linux", "arquivo"].contains(&o) => o,
            _ => "arquivo",
        };
        let colorable = name == "nori" || name == "arquivo";
        // auto: a Nori e imagens suas viram ASCII (letras e algarismos); `cores` = blocos coloridos; `letras` = nuvem 3D
        let ascii = colorable && matches!(style.trim(), "" | "auto" | "ascii");
        let cores = colorable && (ascii || style.trim() == "cores");
        let img_path = || -> anyhow::Result<std::path::PathBuf> {
            let raw = if spec.trim() == "arquivo" || spec.trim() == "custom" { file.trim() } else { spec.trim() };
            if raw.is_empty() {
                anyhow::bail!("fetch.logo = \"arquivo\" precisa de fetch.logo_file (o caminho da imagem)");
            }
            Ok(crate::paths::expand(raw))
        };
        let sprite = if cores {
            Some(if name == "nori" { Sprite::nori() } else { Sprite::from_image(&img_path()?)? })
        } else {
            None
        };
        // letras 3D: sempre que não houver sprite e, com sprite, como reserva (se a máscara da imagem falhar, o sprite basta)
        let mask = Mask::from_spec(spec, file);
        let mut logo = match (mask, &sprite) {
            (Ok(m), _) => Logo::from_mask(&m, name),
            (Err(e), None) => return Err(e),
            (Err(_), Some(_)) => Logo { pts: vec![], sprite: None, ascii: false, fitted: Default::default(), name: name.to_string() },
        };
        logo.sprite = sprite;
        logo.ascii = ascii;
        Ok(logo)
    }

    /// O logo da Nori (o padrão), guardado depois da primeira vez.
    pub fn nori() -> &'static Logo {
        static L: OnceLock<Logo> = OnceLock::new();
        L.get_or_init(|| Logo::load("nori", "", "auto").expect("logo da Nori"))
    }

    /// Escolha do usuário (`fetch.logo` / `--logo`); qualquer problema com a imagem cai no logo da Nori (e fica registrado em `note`).
    pub fn choose(spec: &str, file: &str, style: &str) -> (Logo, Option<String>) {
        match Logo::load(spec, file, style) {
            Ok(l) => (l, None),
            Err(e) => (Logo::load("nori", "", style).unwrap_or_else(|_| Logo::from_mask(&Mask::nori(), "nori")), Some(format!("{e:#}"))),
        }
    }

    /// As linhas do logo (cada uma com exatamente `cols` colunas visíveis): sprite em cores, ou letras 3D.
    pub fn rows(&self, th: &Theme, t: f64, yaw: f64, cols: usize, rows: usize, tc: bool) -> Vec<String> {
        match &self.sprite {
            Some(sp) if self.ascii => self.ascii_rows(sp, th, t, yaw, cols, rows, tc),
            Some(sp) if tc => self.sprite_rows(sp, t, yaw, cols, rows),
            _ => render_with(self, cols, rows, t, yaw).iter().map(|r| logo_line(r, th, tc)).collect(),
        }
    }

    /// ASCII: a mesma imagem girando como moeda, mas cada célula (1 px de largura x 2 de altura) vira uma letra ou algarismo, mais "pesado" quanto
    /// mais claro o ponto, nas cores do tema. Só letras e algarismos, como o logo sempre foi.
    fn ascii_rows(&self, sp: &Sprite, th: &Theme, t: f64, yaw: f64, cols: usize, rows: usize, tc: bool) -> Vec<String> {
        let size = cols.min(rows * 2).max(8);
        let img = {
            let mut c = self.fitted.lock().unwrap_or_else(|e| e.into_inner());
            if c.as_ref().map(|x| x.0) != Some(size) {
                *c = Some((size, sp.fit(size)));
            }
            c.as_ref().map(|x| x.1.clone()).unwrap_or_default()
        };
        let c = yaw.cos();
        let k = c.abs().max(0.06);
        let shade = (0.55 + 0.45 * k) * if c < 0.0 { 0.78 } else { 1.0 };
        let (ox, oy) = (cols.saturating_sub(size) / 2, (rows * 2).saturating_sub(size) / 2);
        // luminância (0..1) do ponto na tela, ou None se vazio
        let sample = |x: usize, y: usize| -> Option<f64> {
            if x < ox || x >= ox + size || y < oy || y >= oy + size {
                return None;
            }
            let u = ((x - ox) as f64 + 0.5 - size as f64 / 2.0) / k;
            let u = if c < 0.0 { -u } else { u };
            let sx = (u + size as f64 / 2.0).floor();
            if sx < 0.0 || sx >= size as f64 {
                return None;
            }
            let p = img[(y - oy) * size + sx as usize];
            (p[3] >= 110).then(|| (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64) / 255.0)
        };
        let ramp: Vec<char> = RAMP.chars().collect();
        let tick = (t * 6.0).floor() as u64;
        (0..rows)
            .map(|r| {
                let mut line = String::new();
                let mut last: Option<Rgb> = None;
                for x in 0..cols {
                    let (a, b) = (sample(x, 2 * r), sample(x, 2 * r + 1));
                    let (lum, cover) = match (a, b) {
                        (None, None) => {
                            line.push(' ');
                            continue;
                        }
                        (Some(a), Some(b)) => ((a + b) / 2.0, 1.0),
                        (Some(a), None) | (None, Some(a)) => (a, 0.5), // célula só metade preenchida: borda, letra mais leve
                    };
                    // estica o contraste (o desenho é claro com contorno escuro) e aplica o sombreamento do giro
                    let br = (((lum - 0.18) / 0.72).clamp(0.0, 1.0).powf(0.8) * shade * (0.55 + 0.45 * cover)).clamp(0.0, 1.0);
                    let h = hash(r as u64 * 7919 + x as u64 * 104_729 + tick * 1_299_709);
                    let jitter = (h % 3) as i64 - 1;
                    let idx = (br * (ramp.len() as f64 - 1.0)).round() as i64 + if br > 0.12 { jitter } else { 0 };
                    let col = th.ramp(0.12 + 0.88 * br);
                    if last != Some(col) {
                        line.push_str(&fg(col, tc));
                        last = Some(col);
                    }
                    line.push(ramp[idx.clamp(0, ramp.len() as i64 - 1) as usize]);
                }
                line.push_str(RESET);
                line
            })
            .collect()
    }

    /// Giro "de moeda": o sprite se estreita com cos(yaw), vira ao passar de lado (aparece o verso, mais escuro) e volta. Blocos de meia
    /// altura (▀ ▄): cada célula mostra dois pixels, então a imagem tem o dobro da resolução vertical.
    fn sprite_rows(&self, sp: &Sprite, t: f64, yaw: f64, cols: usize, rows: usize) -> Vec<String> {
        let size = cols.min(rows * 2).max(8);
        let img = {
            let mut c = self.fitted.lock().unwrap_or_else(|e| e.into_inner());
            if c.as_ref().map(|x| x.0) != Some(size) {
                *c = Some((size, sp.fit(size)));
            }
            c.as_ref().map(|x| x.1.clone()).unwrap_or_default()
        };
        let c = yaw.cos();
        let k = c.abs().max(0.06);
        let shade = (0.52 + 0.48 * k) * if c < 0.0 { 0.80 } else { 1.0 };
        let bob = ((t * 2.4).sin() * 0.9).round() as i64; // flutua 1 pixel
        let (ox, oy) = ((cols.saturating_sub(size)) / 2, (rows * 2).saturating_sub(size) as i64 / 2 + bob);
        let sample = |x: usize, y: usize| -> Option<Rgb> {
            let yy = y as i64 - oy;
            if x < ox || x >= ox + size || yy < 0 || yy >= size as i64 {
                return None;
            }
            let u = ((x - ox) as f64 + 0.5 - size as f64 / 2.0) / k;
            let u = if c < 0.0 { -u } else { u };
            let sx = (u + size as f64 / 2.0).floor();
            if sx < 0.0 || sx >= size as f64 {
                return None;
            }
            let p = img[yy as usize * size + sx as usize];
            (p[3] >= 110).then(|| [(p[0] as f64 * shade) as u8, (p[1] as f64 * shade) as u8, (p[2] as f64 * shade) as u8])
        };
        let f = |c: Rgb| format!("\x1b[38;2;{};{};{}m", c[0], c[1], c[2]);
        let b = |c: Rgb| format!("\x1b[48;2;{};{};{}m", c[0], c[1], c[2]);
        (0..rows)
            .map(|r| {
                let mut line = String::new();
                for x in 0..cols {
                    match (sample(x, 2 * r), sample(x, 2 * r + 1)) {
                        (None, None) => line.push(' '),
                        (Some(t), None) => line.push_str(&format!("{}▀{RESET}", f(t))),
                        (None, Some(u)) => line.push_str(&format!("{}▄{RESET}", f(u))),
                        (Some(t), Some(u)) => line.push_str(&format!("{}{}▀{RESET}", f(t), b(u))),
                    }
                }
                line
            })
            .collect()
    }

    /// Ângulo do quadro parado (e do começo do giro): a Nori é um ícone chapado e lê melhor quase de frente; os demais ficam em 3/4.
    pub fn rest_yaw(&self) -> f64 {
        if self.sprite.is_some() {
            0.0 // de frente
        } else if self.name == "nori" {
            0.2
        } else {
            0.62
        }
    }

    /// Altura máxima do logo em linhas: o sprite em cores já é nítido com 24; as letras 3D ganham detalhe até 30.
    pub fn max_rows(&self) -> usize {
        if self.sprite.is_some() { if self.ascii { 28 } else { 24 } } else { 30 }
    }

    pub fn points(&self) -> usize {
        self.pts.len()
    }
}

// ───────────────────────── rasterização ─────────────────────────
#[derive(Clone, Copy, Default)]
pub struct Cell {
    pub ch: char,
    pub b: f64,
    z: f64,
    pub set: bool,
}

/// Um quadro do logo girando: `cols` x `rows` células. `t` em segundos (anima o brilho das letras), `yaw` em radianos.
pub fn render(cols: usize, rows: usize, t: f64, yaw: f64) -> Vec<Vec<Cell>> {
    render_with(Logo::nori(), cols, rows, t, yaw)
}

pub fn render_with(logo: &Logo, cols: usize, rows: usize, t: f64, yaw: f64) -> Vec<Vec<Cell>> {
    let mut grid = vec![vec![Cell::default(); cols]; rows];
    let pitch = 0.32 + 0.10 * (t * 0.9).sin();
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let light = norm([-0.45, 0.55, 0.80]);
    let dist = 3.4;
    let unit_rows = rows as f64 / 2.0 * 0.76; // 1 unidade do modelo = tantas linhas
    let unit_cols = unit_rows * 2.0; // a célula é ~2x mais alta que larga
    let (ccx, ccy) = (cols as f64 / 2.0, rows as f64 / 2.0);
    for p in &logo.pts {
        // gira em Y (o giro) e inclina em X
        let x1 = p.x * cy + p.z * sy;
        let z1 = -p.x * sy + p.z * cy;
        let y2 = p.y * cp - z1 * sp;
        let z2 = p.y * sp + z1 * cp;
        let (nx1, nz1) = (p.nx * cy + p.nz * sy, -p.nx * sy + p.nz * cy);
        let (ny2, nz2) = (p.ny * cp - nz1 * sp, p.ny * sp + nz1 * cp);
        let f = dist / (dist - z2);
        let (c, r) = ((ccx + x1 * f * unit_cols).floor(), (ccy - y2 * f * unit_rows).floor());
        if c < 0.0 || r < 0.0 || c >= cols as f64 || r >= rows as f64 {
            continue;
        }
        let cell = &mut grid[r as usize][c as usize];
        if cell.set && cell.z >= z2 {
            continue;
        }
        let diff = (nx1 * light[0] + ny2 * light[1] + nz2 * light[2]).max(0.0);
        let rim = (1.0 - nz2.abs()).powi(3) * 0.18; // as laterais pegam um brilho de contorno
        let b = (0.10 + 0.82 * diff.powf(0.85) + rim) * (0.86 + 0.14 * (z2 + 1.0) / 2.0);
        *cell = Cell { ch: ' ', b: b.clamp(0.0, 1.0), z: z2, set: true };
    }
    // escolhe a letra/algarismo; pequena variação (muda ~6x por segundo) para o logo "cintilar"
    let ramp: Vec<char> = RAMP.chars().collect();
    let tick = (t * 6.0).floor() as u64;
    for (r, row) in grid.iter_mut().enumerate() {
        for (c, cell) in row.iter_mut().enumerate() {
            if !cell.set {
                continue;
            }
            let h = hash(r as u64 * 7919 + c as u64 * 104_729 + tick * 1_299_709);
            let jitter = (h % 3) as i64 - 1;
            let contrast = ((cell.b - 0.12) / 0.74).clamp(0.0, 1.0); // estica a faixa útil: sobram letras pesadas nos brilhos
            let idx = (contrast * (ramp.len() as f64 - 1.0)).round() as i64 + if cell.b > 0.12 { jitter } else { 0 };
            cell.ch = ramp[idx.clamp(0, ramp.len() as i64 - 1) as usize];
        }
    }
    grid
}

fn norm(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

fn hash(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^ (x >> 33)
}

// ───────────────────────── cores no terminal ─────────────────────────
fn truecolor() -> bool {
    std::env::var("COLORTERM").map(|c| c == "truecolor" || c == "24bit").unwrap_or(false)
}

fn fg(c: Rgb, tc: bool) -> String {
    if tc {
        format!("\x1b[38;2;{};{};{}m", c[0], c[1], c[2])
    } else {
        // 256 cores: cubo 6x6x6
        let q = |v: u8| (v as u32 * 5 + 127) / 255;
        format!("\x1b[38;5;{}m", 16 + 36 * q(c[0]) + 6 * q(c[1]) + q(c[2]))
    }
}
const RESET: &str = "\x1b[0m";

fn logo_line(row: &[Cell], th: &Theme, tc: bool) -> String {
    let mut s = String::new();
    let mut last: Option<Rgb> = None;
    for c in row {
        if !c.set {
            s.push(' ');
            continue;
        }
        let col = th.ramp(c.b);
        if last != Some(col) {
            s.push_str(&fg(col, tc));
            last = Some(col);
        }
        s.push(c.ch);
    }
    s.push_str(RESET);
    s
}

// ───────────────────────── informações do sistema ─────────────────────────
pub fn fmt_uptime(secs: u64) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    match (d, h) {
        (0, 0) => format!("{m} min"),
        (0, _) => format!("{h} h {m} min"),
        _ => format!("{d} d {h} h {m} min"),
    }
}

pub fn gib(kb: u64) -> String {
    format!("{:.1} GiB", kb as f64 / 1_048_576.0)
}

pub fn os_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(&format!("{key}=")).map(|v| v.trim().trim_matches('"').to_string()))
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn count_dirs(p: &str) -> usize {
    std::fs::read_dir(p).map(|r| r.flatten().filter(|e| e.path().is_dir()).count()).unwrap_or(0)
}

fn packages() -> String {
    let mut v = vec![];
    let pac = count_dirs("/var/lib/pacman/local");
    if pac > 0 {
        v.push(format!("{pac} (pacman)"));
    }
    let dpkg = read("/var/lib/dpkg/status").matches("Status: install ok installed").count();
    if dpkg > 0 {
        v.push(format!("{dpkg} (dpkg)"));
    }
    let fp = count_dirs("/var/lib/flatpak/app") + dirs::home_dir().map(|h| count_dirs(&h.join(".local/share/flatpak/app").display().to_string())).unwrap_or(0);
    if fp > 0 {
        v.push(format!("{fp} (flatpak)"));
    }
    if v.is_empty() { "—".into() } else { v.join(", ") }
}

fn proc_comm(pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|s| s.trim().to_string())
}

fn ppid(pid: u32) -> Option<u32> {
    let st = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    st.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

fn terminal() -> String {
    if let Ok(t) = std::env::var("TERM_PROGRAM") {
        return t;
    }
    let skip = ["sh", "bash", "zsh", "fish", "dash", "serp", "nori", "tmux", "tmux: server", "screen", "sudo", "su", "script", "nu", "xonsh", "login", "sshd"];
    let mut pid = std::process::id();
    for _ in 0..8 {
        let Some(pp) = ppid(pid) else { break };
        if pp <= 1 {
            break;
        }
        if let Some(c) = proc_comm(pp) {
            if !skip.contains(&c.as_str()) {
                return c.trim_start_matches('.').trim_end_matches("-wrapped").to_string();
            }
        }
        pid = pp;
    }
    std::env::var("TERM").unwrap_or_default()
}

fn window_manager() -> String {
    for k in ["XDG_CURRENT_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() {
                return v;
            }
        }
    }
    let known = ["bspwm", "i3", "sway", "Hyprland", "dwm", "awesome", "openbox", "xmonad", "qtile", "herbstluftwm", "river", "niri"];
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            if let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) {
                if let Some(c) = proc_comm(pid) {
                    if known.contains(&c.as_str()) {
                        return c;
                    }
                }
            }
        }
    }
    "—".into()
}

fn cpu() -> String {
    let t = read("/proc/cpuinfo");
    let name = t.lines().find_map(|l| l.strip_prefix("model name").and_then(|r| r.split_once(':')).map(|(_, v)| v.trim().to_string())).unwrap_or_else(|| "?".into());
    let n = t.lines().filter(|l| l.starts_with("processor")).count();
    let name = name.replace("(R)", "").replace("(TM)", "").split_whitespace().filter(|w| !["CPU", "Processor", "with", "Radeon", "Graphics"].contains(w)).collect::<Vec<_>>().join(" ");
    let ghz = read("/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq").trim().parse::<f64>().map(|k| format!(" @ {:.2} GHz", k / 1_000_000.0)).unwrap_or_default();
    format!("{name} ({n}){ghz}")
}

fn gpu() -> String {
    let out = std::process::Command::new("lspci").arg("-mm").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    out.lines()
        .find(|l| l.contains("VGA") || l.contains("3D controller") || l.contains("Display controller"))
        .map(|l| {
            let f: Vec<&str> = l.split('"').collect();
            f.get(5).map(|s| s.to_string()).unwrap_or_else(|| "?".into())
        })
        .unwrap_or_else(|| "—".into())
}

fn memory() -> (u64, u64) {
    let t = read("/proc/meminfo");
    let g = |k: &str| t.lines().find_map(|l| l.strip_prefix(k).and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse::<u64>().ok())).unwrap_or(0);
    let (total, avail) = (g("MemTotal:"), g("MemAvailable:"));
    (total.saturating_sub(avail), total)
}

fn disk() -> (u64, u64) {
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c"/".as_ptr(), &mut s) == 0 {
            let (bs, total, free) = (s.f_frsize, s.f_blocks, s.f_bavail);
            return ((total - free) * bs / 1024, total * bs / 1024);
        }
    }
    (0, 0)
}

fn battery() -> Option<String> {
    for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        if e.file_name().to_string_lossy().starts_with("BAT") {
            let d = e.path();
            let cap = std::fs::read_to_string(d.join("capacity")).ok()?;
            let st = std::fs::read_to_string(d.join("status")).unwrap_or_default();
            return Some(format!("{}% ({})", cap.trim(), match st.trim() { "Charging" => "carregando", "Discharging" => "descarregando", "Full" => "cheia", "Not charging" => "na tomada", o => o }));
        }
    }
    None
}

fn hostname() -> String {
    let mut buf = [0u8; 256];
    unsafe {
        if libc::gethostname(buf.as_mut_ptr() as *mut libc::c_char, buf.len()) == 0 {
            return String::from_utf8_lossy(&buf[..buf.iter().position(|&b| b == 0).unwrap_or(0)]).to_string();
        }
    }
    "?".into()
}

fn bar(frac: f64, width: usize, on: Rgb, off: Rgb, tc: bool) -> String {
    let n = ((frac.clamp(0.0, 1.0) * width as f64).round() as usize).min(width);
    format!("{}{}{}{}{}", fg(on, tc), "▰".repeat(n), fg(off, tc), "▱".repeat(width - n), RESET)
}

struct Info {
    title: String,
    rows: Vec<(String, String, String)>, // ícone, rótulo, valor (o valor pode já ter cor)
}

fn collect(th: &Theme, icons: bool, tc: bool) -> Info {
    let os_rel = read("/etc/os-release");
    let os = os_value(&os_rel, "PRETTY_NAME").unwrap_or_else(|| "Linux".into());
    let kernel = read("/proc/sys/kernel/osrelease").trim().to_string();
    let up = read("/proc/uptime").split_whitespace().next().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0) as u64;
    let (mu, mt) = memory();
    let (du, dt) = disk();
    let shell = std::env::var("SHELL").ok().and_then(|s| s.rsplit('/').next().map(String::from)).unwrap_or_else(|| "?".into());
    let i = |s: &str| if icons { s.to_string() } else { String::new() };
    let mem_frac = if mt > 0 { mu as f64 / mt as f64 } else { 0.0 };
    let dsk_frac = if dt > 0 { du as f64 / dt as f64 } else { 0.0 };
    let mut rows = vec![
        (i("󰣇"), "SO".into(), os),
        (i("󰌽"), "Kernel".into(), kernel),
        (i("󰅐"), "Uptime".into(), fmt_uptime(up)),
        (i("󰏖"), "Pacotes".into(), packages()),
        (i("\u{f120}"), "Shell".into(), shell),
        (i("󰖲"), "WM".into(), window_manager()),
        (i("\u{f018d}"), "Terminal".into(), terminal()),
        (i("󰍛"), "CPU".into(), cpu()),
        (i("󰢮"), "GPU".into(), gpu()),
        (i("󰘚"), "Memória".into(), format!("{} / {}  {}", gib(mu), gib(mt), bar(mem_frac, 8, th.mid, th.shadow, tc))),
        (i("󰋊"), "Disco".into(), format!("{} / {}  {}", gib(du), gib(dt), bar(dsk_frac, 8, th.mid, th.shadow, tc))),
    ];
    if let Some(b) = battery() {
        rows.push((i("󰁹"), "Bateria".into(), b));
    }
    if !th.name.is_empty() {
        rows.push((i("󰏘"), "Tema".into(), th.name.clone()));
    }
    // modo de demonstração (capturas para a documentação): não mostra o seu usuário nem o nome da máquina
    let title = if std::env::var_os("NORI_DEMO").is_some() { "nori@desktop".to_string() } else { format!("{}@{}", crate::lockui::pam::current_user(), hostname()) };
    Info { title, rows }
}

fn info_lines(info: &Info, th: &Theme, tc: bool) -> Vec<String> {
    let mut out = vec![];
    let (user, host) = info.title.split_once('@').unwrap_or((&info.title, ""));
    out.push(format!("{}{user}{}@{}{host}{RESET}", fg(th.label, tc), fg(th.sub, tc), fg(th.hi, tc)));
    out.push(format!("{}{}{RESET}", fg(th.shadow, tc), "─".repeat(info.title.chars().count().max(24))));
    let lw = info.rows.iter().map(|r| r.1.chars().count()).max().unwrap_or(8);
    for (icon, label, val) in &info.rows {
        let ic = if icon.is_empty() { String::new() } else { format!("{}{icon}{RESET}  ", fg(th.mid, tc)) };
        out.push(format!("{ic}{}{label:<lw$}{RESET}  {}{val}{RESET}", fg(th.label, tc), fg(th.text, tc)));
    }
    out.push(String::new());
    let sw: String = th.swatches.iter().map(|c| format!("{}███{RESET} ", fg(*c, tc))).collect();
    out.push(sw);
    out
}

/// Tira os códigos de cor (ESC [ ... m) do texto.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' && it.peek() == Some(&'[') {
            for d in it.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

// ───────────────────────── reações do logo ─────────────────────────
/// Soma dos tempos (ocioso, total) da primeira linha de /proc/stat.
pub fn cpu_times(stat: &str) -> Option<(u64, u64)> {
    let l = stat.lines().next()?;
    let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 5 {
        return None;
    }
    Some((v[3] + v.get(4).copied().unwrap_or(0), v.iter().take(8).sum()))
}

/// Uso da CPU (0 a 1) entre duas leituras de `cpu_times`.
pub fn cpu_usage(a: (u64, u64), b: (u64, u64)) -> f64 {
    let (di, dt) = (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
    if dt == 0 { 0.0 } else { (1.0 - di as f64 / dt as f64).clamp(0.0, 1.0) }
}

/// Alarme da bateria: 0 (tudo bem) a 1 (quase no fim). Só conta se está descarregando e abaixo de 20 %.
pub fn battery_alarm(capacity: Option<u32>, charging: bool) -> f64 {
    match capacity {
        Some(c) if !charging && c < 20 => ((20.0 - c as f64) / 20.0).clamp(0.15, 1.0),
        _ => 0.0,
    }
}

/// Velocidade do giro: a CPU carregada acelera e a bateria fraca cansa a iguana (devagar).
pub fn spin_speed(usage: f64, alarm: f64) -> f64 {
    (0.75 + 2.6 * usage.clamp(0.0, 1.0)) * (1.0 - 0.55 * alarm.clamp(0.0, 1.0))
}

fn battery_numbers() -> Option<(u32, bool)> {
    for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        if e.file_name().to_string_lossy().starts_with("BAT") {
            let d = e.path();
            let cap = std::fs::read_to_string(d.join("capacity")).ok()?.trim().parse().ok()?;
            let st = std::fs::read_to_string(d.join("status")).unwrap_or_default();
            return Some((cap, matches!(st.trim(), "Charging" | "Full" | "Not charging")));
        }
    }
    None
}

// ───────────────────────── tela ─────────────────────────
fn term_size() -> (usize, usize) {
    if std::io::stdout().is_terminal() {
        if let Ok((c, r)) = ratatui::crossterm::terminal::size() {
            return (c as usize, r as usize);
        }
    }
    let env = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    (env("COLUMNS", 120), env("LINES", 30))
}

/// Tamanho do logo (colunas, linhas) conforme o terminal: o logo tem a proporção ~2:1 das células.
fn logo_size(info: bool, max_rows: usize) -> (usize, usize) {
    let (tc, tr) = term_size();
    let mut rows = tr.saturating_sub(2).clamp(10, max_rows);
    let need = |r: usize| (r as f64 * 2.1).round() as usize + if info { 4 + 52 } else { 0 };
    while rows > 10 && need(rows) > tc {
        rows -= 1;
    }
    ((rows as f64 * 2.1).round() as usize, rows)
}

fn compose(logo: &Logo, th: &Theme, info: &Info, t: f64, yaw: f64, cols: usize, rows: usize, tc: bool, show_info: bool) -> Vec<String> {
    let logo_rows = logo.rows(th, t, yaw, cols, rows, tc);
    let lines = if show_info { info_lines(info, th, tc) } else { vec![] };
    let top = rows.saturating_sub(lines.len()) / 2;
    (0..rows)
        .map(|r| {
            let mut s = logo_rows[r].clone();
            if let Some(l) = lines.get(r.wrapping_sub(top)).filter(|_| r >= top) {
                s.push_str("    ");
                s.push_str(l);
            }
            s
        })
        .collect()
}

/// Um quadro estático do logo (sem as informações), para o fastfetch usar como logo (`generated/nori-logo.ans`).
pub fn static_logo(th: &Theme, logo: &Logo) -> String {
    let rows = logo.rows(th, 0.0, logo.rest_yaw(), 40, 19, true);
    let mut s = String::new();
    // linhas vazias do topo e da base não entram: o fastfetch alinha pelo texto que sobra
    for row in rows.iter().filter(|r| !strip_ansi(r).trim().is_empty()) {
        s.push_str(row);
        s.push('\n');
    }
    s
}

pub fn run(once: bool, seconds: f64, fps: u32, icons: bool, logo_only: bool, logo_arg: Option<&str>, style_arg: Option<&str>) -> Result<()> {
    let mut th = Theme::load();
    // logo: --logo na linha de comando, senão fetch.logo / fetch.logo_file das configurações
    let cfg = crate::config::Settings::load().map(|s| s.fetch).unwrap_or_default();
    let logo = match logo_arg {
        Some(spec) => Logo::load(spec, &cfg.logo_file, style_arg.unwrap_or(&cfg.style)).with_context(|| format!("--logo {spec}"))?,
        None => Logo::choose(&cfg.logo, &cfg.logo_file, style_arg.unwrap_or(&cfg.style)).0, // problema com a imagem: cai no logo da Nori, sem barulho (isto roda no .zshrc)
    };
    let (cap, charging) = battery_numbers().map(|(c, ch)| (Some(c), ch)).unwrap_or((None, true));
    th.alarm = battery_alarm(cap, charging);
    let tc = truecolor();
    let interactive = std::io::stdout().is_terminal() && !once;
    let info = collect(&th, icons, tc);
    let (cols, rows) = logo_size(!logo_only, logo.max_rows());
    let mut out = std::io::stdout().lock();
    if !interactive {
        let plain = !std::io::stdout().is_terminal(); // redirecionado para arquivo/pipe: sem códigos de cor
        for l in compose(&logo, &th, &info, 0.0, logo.rest_yaw(), cols, rows, tc, !logo_only) {
            writeln!(out, "{}", if plain { strip_ansi(&l) } else { l })?;
        }
        return Ok(());
    }
    use ratatui::crossterm::{
        event::{self, Event},
        terminal,
    };
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = terminal::disable_raw_mode();
            print!("\x1b[?25h");
            let _ = std::io::stdout().flush();
        }
    }
    let can_raw = terminal::enable_raw_mode().is_ok();
    let _g = Guard;
    write!(out, "\x1b[?25l")?;
    let start = Instant::now();
    let frame_dt = Duration::from_secs_f64(1.0 / fps.clamp(5, 60) as f64);
    let mut first = true;
    let mut yaw = logo.rest_yaw();
    let mut last = Instant::now();
    let mut prev_cpu = cpu_times(&read("/proc/stat"));
    let mut usage = 0.0;
    loop {
        let t = start.elapsed().as_secs_f64();
        // o giro reage à CPU (mais carga, mais rápido) e à bateria (fraca: devagar e avermelhado)
        let now_cpu = cpu_times(&read("/proc/stat"));
        if let (Some(a), Some(b)) = (prev_cpu, now_cpu) {
            usage = usage * 0.7 + cpu_usage(a, b) * 0.3; // suaviza
        }
        prev_cpu = now_cpu;
        let dt = last.elapsed().as_secs_f64();
        last = Instant::now();
        yaw += dt * 1.15 * spin_speed(usage, th.alarm);
        let frame = compose(&logo, &th, &info, t, yaw, cols, rows, tc, !logo_only);
        if !first {
            write!(out, "\x1b[{rows}A")?;
        }
        first = false;
        for l in &frame {
            write!(out, "\r{l}\x1b[K\n")?;
        }
        out.flush()?;
        if seconds > 0.0 && t >= seconds {
            break;
        }
        // espera o próximo quadro; qualquer tecla encerra
        let deadline = Instant::now() + frame_dt;
        let mut stop = false;
        while can_raw && Instant::now() < deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if event::poll(left.min(Duration::from_millis(20)))? {
                if let Event::Key(_) = event::read()? {
                    stop = true; // qualquer tecla (inclusive Ctrl+C e Esc) encerra e deixa o último quadro na tela
                }
            }
        }
        if !can_raw {
            std::thread::sleep(frame_dt);
        }
        if stop {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn th() -> Theme {
        Theme::from_map(&Default::default(), "teste")
    }

    #[test]
    fn a_forma_do_logo_tem_o_tamanho_declarado() {
        let arch = crate::logo_mask::ROWS;
        assert_eq!(arch.len(), crate::logo_mask::H);
        assert!(arch.iter().all(|r| r.len() == crate::logo_mask::W && r.bytes().all(|b| b == b'0' || b == b'1')));
        let m = Mask::arch();
        assert!(m.ink() > 1500 && m.ink() < 4500, "tinta = {}", m.ink());
        assert!(Logo::from_mask(&m, "arch").points() > m.ink() * 2);
        assert!(Logo::nori().points() >= Mask::nori().ink() * 2, "dois pontos por pixel (frente e verso)");
    }

    #[test]
    fn cada_logo_gira_e_cabe_na_grade() {
        for spec in ["nori", "arch", "linux"] {
            let logo = Logo::load(spec, "", "letras").unwrap();
            for yaw in [0.0, 0.9, 1.6, 3.2] {
                let g = render_with(&logo, 44, 21, 0.4, yaw);
                let n = g.iter().flatten().filter(|c| c.set).count();
                assert!(n > 60, "{spec} yaw {yaw}: só {n} células");
                assert!(g.iter().all(|r| !r[0].set && !r[43].set), "{spec} yaw {yaw}: encostou nas laterais");
                if yaw == 0.0 {
                    assert!(g[0].iter().all(|c| !c.set) && g[20].iter().all(|c| !c.set), "{spec}: encostou em cima/embaixo");
                }
            }
        }
        // os três desenhos são diferentes entre si
        let f = |s: &str| render_with(&Logo::load(s, "", "letras").unwrap(), 44, 21, 0.0, 0.0).iter().flatten().map(|c| c.set).collect::<Vec<_>>();
        assert!(f("nori") != f("arch") && f("arch") != f("linux") && f("nori") != f("linux"));
    }

    fn vis(s: &str) -> usize {
        strip_ansi(s).chars().count()
    }

    #[test]
    fn sprite_da_nori_tem_cores_e_a_largura_certa() {
        let logo = Logo::load("nori", "", "cores").unwrap();
        let logo = &logo;
        assert!(logo.sprite.is_some() && !logo.ascii, "cores = blocos coloridos");
        assert_eq!(logo.rest_yaw(), 0.0);
        let rows = logo.rows(&th(), 0.0, 0.0, 50, 24, true);
        assert_eq!(rows.len(), 24);
        assert!(rows.iter().all(|r| vis(r) == 50), "toda linha ocupa exatamente as colunas pedidas");
        assert!(rows.iter().any(|r| r.contains("\x1b[38;2;") && r.contains('▀')), "blocos de meia altura em 24 bits");
        let ink = rows.iter().map(|r| strip_ansi(r).chars().filter(|c| *c != ' ').count()).sum::<usize>();
        assert!(ink > 150, "a Nori quase não aparece: {ink} células");
    }

    #[test]
    fn sprite_gira_como_moeda_e_o_verso_e_mais_escuro() {
        let logo = Logo::load("nori", "", "cores").unwrap();
        let logo = &logo;
        let width = |yaw: f64| {
            let rows = logo.rows(&th(), 0.0, yaw, 50, 24, true);
            (0..50).filter(|&c| rows.iter().any(|r| strip_ansi(r).chars().nth(c).is_some_and(|x| x != ' '))).count()
        };
        let (front, quarter, edge) = (width(0.0), width(1.0), width(std::f64::consts::FRAC_PI_2));
        assert!(front > quarter && quarter > edge, "estreita ao girar: {front} {quarter} {edge}");
        assert!(edge <= 4, "de lado vira uma linha fina: {edge}");
        // o verso (cos < 0) é a imagem espelhada e mais escura
        let lum = |yaw: f64| -> u64 {
            logo.rows(&th(), 0.0, yaw, 50, 24, true).iter().flat_map(|r| r.split("\x1b[38;2;").skip(1).map(|p| p.split('m').next().unwrap_or("").split(';').filter_map(|n| n.parse::<u64>().ok()).sum::<u64>()).collect::<Vec<_>>()).sum()
        };
        let (f, b) = (lum(0.3), lum(std::f64::consts::PI - 0.3));
        assert!(b < f, "o verso deveria ser mais escuro: {b} >= {f}");
    }

    #[test]
    fn sem_24_bits_cai_nas_letras_3d() {
        let rows = Logo::load("nori", "", "cores").unwrap().rows(&th(), 0.0, 0.3, 46, 22, false);
        assert!(rows.iter().all(|r| !r.contains('▀')), "sem 24 bits não usa os blocos coloridos");
        assert!(rows.iter().any(|r| strip_ansi(r).chars().any(|c| c.is_ascii_alphanumeric())));
    }

    #[test]
    fn nori_padrao_e_ascii_so_com_letras_e_algarismos() {
        let logo = Logo::nori();
        assert!(logo.sprite.is_some() && logo.ascii, "o padrão é a Nori em ASCII");
        for tc in [true, false] {
            let rows = logo.rows(&th(), 0.3, 0.0, 50, 26, tc);
            assert_eq!(rows.len(), 26);
            assert!(rows.iter().all(|r| vis(r) == 50), "toda linha tem exatamente 50 colunas");
            let chars: String = rows.iter().map(|r| strip_ansi(r)).collect();
            assert!(chars.chars().all(|c| c == ' ' || c.is_ascii_alphanumeric()), "só letras e algarismos");
            assert!(!chars.contains('▀') && !chars.contains('▄'));
            assert!(chars.chars().filter(|c| *c != ' ').count() > 200, "a Nori quase não aparece");
        }
        // gira como moeda também em ASCII: de lado fica fino, e o verso (cos < 0) é mais escuro
        let width = |yaw: f64| {
            let rows = logo.rows(&th(), 0.0, yaw, 50, 26, true);
            (0..50).filter(|&c| rows.iter().any(|r| strip_ansi(r).chars().nth(c).is_some_and(|x| x != ' '))).count()
        };
        assert!(width(0.0) > width(1.0) && width(1.0) > width(std::f64::consts::FRAC_PI_2), "estreita ao girar");
        assert!(width(std::f64::consts::FRAC_PI_2) <= 4);
    }

    #[test]
    fn estilo_letras_forca_as_letras_e_cores_vale_para_imagem_propria() {
        assert!(Logo::load("nori", "", "letras").unwrap().sprite.is_none());
        assert!(Logo::load("arch", "", "auto").unwrap().sprite.is_none(), "arch é só letras");
        assert!(Logo::load("arch", "", "cores").unwrap().sprite.is_none());
        assert!(Logo::load("arch", "", "ascii").unwrap().sprite.is_none(), "arch segue em letras 3D");
        let d = std::env::temp_dir().join(format!("nori-sprite-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut img = image::RgbaImage::from_pixel(120, 90, image::Rgba([0, 0, 0, 0]));
        for y in 10..80 {
            for x in 20..100 {
                img.put_pixel(x, y, image::Rgba([200, 40, 40, 255]));
            }
        }
        let p = d.join("logo.png");
        img.save(&p).unwrap();
        let l = Logo::load(p.to_str().unwrap(), "", "auto").unwrap();
        let rows = l.rows(&th(), 0.0, 0.0, 40, 20, true);
        assert!(!rows.iter().any(|r| r.contains("200;40;40")), "imagem própria em ASCII usa as cores do tema, não as da imagem");
        let cl = Logo::load(p.to_str().unwrap(), "", "cores").unwrap();
        assert!(cl.rows(&th(), 0.0, 0.0, 40, 20, true).iter().any(|r| r.contains("200;40;40")), "com estilo cores a cor da imagem aparece");
        assert!(Logo::load(p.to_str().unwrap(), "", "letras").unwrap().sprite.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn logo_com_problema_cai_no_da_nori() {
        let (l, note) = Logo::choose("/nao/existe.png", "", "auto");
        assert_eq!(l.name, "nori");
        assert!(note.is_some());
        assert!(Logo::choose("", "", "auto").1.is_none());
    }

    #[test]
    fn o_logo_so_usa_letras_e_algarismos() {
        assert!(RAMP.chars().all(|c| c.is_ascii_alphanumeric()));
        for yaw in [0.0, 0.7, 1.6, 3.2, 4.5] {
            let g = render(44, 21, 1.3, yaw);
            let mut n = 0;
            for row in &g {
                for c in row.iter().filter(|c| c.set) {
                    assert!(c.ch.is_ascii_alphanumeric(), "caractere inválido {:?}", c.ch);
                    assert!((0.0..=1.0).contains(&c.b));
                    n += 1;
                }
            }
            assert!(n > 90, "yaw {yaw}: só {n} células");
        }
    }

    #[test]
    fn o_logo_gira_de_verdade() {
        let a = render(44, 21, 0.0, 0.0);
        let b = render(44, 21, 0.0, 1.2);
        let diff = a.iter().flatten().zip(b.iter().flatten()).filter(|(x, y)| x.set != y.set || x.ch != y.ch).count();
        assert!(diff > 100, "quase não mudou: {diff}");
        // de lado (90°) o logo é fino; de frente é largo
        let width = |g: &Vec<Vec<Cell>>| (0..44).filter(|&c| g.iter().any(|r| r[c].set)).count();
        assert!(width(&render(44, 21, 0.0, std::f64::consts::FRAC_PI_2)) + 12 < width(&render(44, 21, 0.0, 0.0)), "de lado deveria ser bem mais fino");
    }

    #[test]
    fn o_logo_cabe_na_grade() {
        let g = render(40, 19, 0.0, 0.0);
        // sem nada colado nas bordas: sobra margem dos quatro lados
        assert!(g[0].iter().all(|c| !c.set) && g[18].iter().all(|c| !c.set), "encostou em cima/embaixo");
        assert!(g.iter().all(|r| !r[0].set && !r[39].set), "encostou nas laterais");
    }

    #[test]
    fn formatos_das_informacoes() {
        assert_eq!(fmt_uptime(59), "0 min");
        assert_eq!(fmt_uptime(3 * 3600 + 5 * 60), "3 h 5 min");
        assert_eq!(fmt_uptime(2 * 86_400 + 3600), "2 d 1 h 0 min");
        assert_eq!(gib(1_048_576), "1.0 GiB");
        assert_eq!(os_value("NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\n", "PRETTY_NAME").as_deref(), Some("Arch Linux"));
        assert_eq!(os_value("ID=arch\n", "PRETTY_NAME"), None);
    }

    #[test]
    fn linhas_tem_a_mesma_altura_do_logo_e_cores() {
        let info = Info { title: "eu@pc".into(), rows: vec![("".into(), "SO".into(), "Arch".into())] };
        let lines = compose(Logo::nori(), &th(), &info, 0.0, 0.6, 40, 19, true, true);
        assert_eq!(lines.len(), 19);
        assert!(lines.iter().any(|l| l.contains("Arch")));
        assert!(lines.iter().any(|l| l.contains("\x1b[38;2;")));
        assert!(!static_logo(&th(), Logo::nori()).is_empty());
    }

    #[test]
    fn uso_da_cpu_e_alarme_da_bateria() {
        let a = cpu_times("cpu  100 0 100 800 0 0 0 0 0 0\ncpu0 1 1 1 1").unwrap();
        let b = cpu_times("cpu  200 0 200 1000 0 0 0 0 0 0").unwrap();
        assert_eq!(a, (800, 1000));
        assert!((cpu_usage(a, b) - 0.5).abs() < 0.01, "{}", cpu_usage(a, b));
        assert_eq!(cpu_usage(a, a), 0.0);
        assert!(cpu_times("lixo").is_none());
        assert_eq!(battery_alarm(Some(80), false), 0.0);
        assert_eq!(battery_alarm(Some(10), true), 0.0, "carregando não alarma");
        assert_eq!(battery_alarm(None, false), 0.0);
        assert!(battery_alarm(Some(5), false) > battery_alarm(Some(15), false));
        assert!(spin_speed(1.0, 0.0) > 3.0 * spin_speed(0.0, 0.0) - 0.5);
        assert!(spin_speed(0.5, 1.0) < spin_speed(0.5, 0.0), "bateria fraca cansa");
    }

    #[test]
    fn alarme_tinge_o_logo_de_vermelho() {
        let mut t = th();
        let normal = t.ramp(0.8);
        t.alarm = 1.0;
        let c = t.ramp(0.8);
        assert_ne!(normal, c);
        let dist = |x: Rgb, y: Rgb| (0..3).map(|i| (x[i] as i32 - y[i] as i32).abs()).sum::<i32>();
        assert!(dist(c, t.error) < dist(normal, t.error), "deveria chegar mais perto da cor de erro");
    }

    #[test]
    fn tira_os_codigos_de_cor() {
        assert_eq!(strip_ansi("\x1b[38;2;1;2;3mabc\x1b[0m d"), "abc d");
    }

    #[test]
    fn cores_256_para_terminais_sem_truecolor() {
        assert!(fg([255, 0, 0], false).starts_with("\x1b[38;5;"));
        assert_eq!(fg([255, 0, 0], false), "\x1b[38;5;196m");
    }
}
