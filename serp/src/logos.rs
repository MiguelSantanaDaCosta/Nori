// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Formas (máscaras de bits) dos logos que o `nori fetch` gira em 3D.
//!
//! - **nori** (padrão): a iguana albina da Nori, vista de cima, desenhada aqui com o cairo (silhueta com olhos e manchas vazados);
//! - **arch**: o símbolo do Arch Linux (`logo_mask.rs`);
//! - **linux**: um pinguim genérico, para qualquer distribuição;
//! - **uma imagem sua** (`--logo ~/logo.png` ou `fetch.logo = "arquivo"` + `fetch.logo_file`): PNG/JPEG/WebP… com fundo transparente
//!   (vale o canal alfa) ou com fundo liso (vale tudo o que difere da cor do canto). Serve para o logo de qualquer distribuição.
use crate::logo_mask;
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface, Operator};
use std::path::Path;

pub const LOGOS: &[&str] = &["nori", "arch", "linux", "arquivo"];

/// Estilos de desenho: `auto` (= `ascii` para a Nori e imagens suas; Arch e pinguim em letras 3D), `ascii` (a imagem em letras e algarismos, girando como moeda), `cores` (blocos coloridos) e `letras` (nuvem 3D de letras).
pub const STYLES: &[&str] = &["auto", "ascii", "cores", "letras"];

/// Imagem em cores (RGBA "direto", não pré-multiplicada) para o `nori fetch` desenhar com blocos de meia altura.
#[derive(Clone)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    px: Vec<[u8; 4]>,
}

impl Sprite {
    /// A Nori de verdade, em cores (o retrato da mascote, `Colors::albina`).
    pub fn nori() -> Self {
        const N: i32 = 360;
        let surf = crate::lockui::mascot::Iguana::portrait_surface(&crate::lockui::mascot::Colors::albina(), N, "idle").expect("retrato da Nori");
        let mut surf = surf;
        surf.flush();
        let stride = surf.stride() as usize;
        let data = surf.data().expect("pixels");
        let mut px = Vec::with_capacity((N * N) as usize);
        for y in 0..N as usize {
            for x in 0..N as usize {
                // ARGB32 little-endian = bytes B,G,R,A com cores PRÉ-multiplicadas: desfaz a multiplicação
                let i = y * stride + x * 4;
                let (b, g, r, a) = (data[i] as u32, data[i + 1] as u32, data[i + 2] as u32, data[i + 3] as u32);
                let un = |c: u32| if a == 0 { 0 } else { ((c * 255 + a / 2) / a).min(255) as u8 };
                px.push([un(r), un(g), un(b), a as u8]);
            }
        }
        Sprite { w: N as usize, h: N as usize, px }.trim()
    }

    /// Imagem do usuário: usa o alfa; sem transparência, o que difere da cor do canto vira forma e o fundo some.
    pub fn from_image(path: &Path) -> Result<Self> {
        let img = image::open(path).with_context(|| format!("não consegui abrir a imagem {}", path.display()))?.to_rgba8();
        let (iw, ih) = (img.width() as usize, img.height() as usize);
        if iw < 8 || ih < 8 || iw > 8000 || ih > 8000 {
            bail!("imagem com tamanho inadequado ({iw}x{ih}): use algo entre 8 e 8000 px");
        }
        let has_alpha = img.pixels().any(|p| p[3] < 250);
        let corner = img.get_pixel(0, 0).0;
        let mut px = Vec::with_capacity(iw * ih);
        for p in img.pixels() {
            let mut q = p.0;
            if !has_alpha {
                let d = (0..3).map(|i| (q[i] as f64 - corner[i] as f64).abs()).sum::<f64>() / 3.0;
                q[3] = ((d / 40.0).clamp(0.0, 1.0) * 255.0) as u8;
            }
            px.push(q);
        }
        let s = Sprite { w: iw, h: ih, px }.trim();
        if s.px.iter().filter(|p| p[3] >= 128).count() < 40 {
            bail!("não achei nenhuma forma na imagem (use um logo com fundo transparente ou de cor lisa)");
        }
        Ok(s)
    }

    /// Recorta nas bordas opacas e deixa quadrada (com margem transparente), para o ajuste de tamanho ficar previsível.
    fn trim(self) -> Self {
        let (mut x0, mut y0, mut x1, mut y1) = (self.w, self.h, 0usize, 0usize);
        for y in 0..self.h {
            for x in 0..self.w {
                if self.px[y * self.w + x][3] >= 128 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        if x1 < x0 || y1 < y0 {
            return self;
        }
        let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
        let side = bw.max(bh);
        let mut px = vec![[0u8; 4]; side * side];
        let (ox, oy) = ((side - bw) / 2, (side - bh) / 2);
        for y in 0..bh {
            for x in 0..bw {
                px[(y + oy) * side + x + ox] = self.px[(y0 + y) * self.w + x0 + x];
            }
        }
        Sprite { w: side, h: side, px }
    }

    /// O sprite em `size` x `size` (média de área, com o alfa ponderado: sem franjas escuras nas bordas).
    pub fn fit(&self, size: usize) -> Vec<[u8; 4]> {
        let mut out = vec![[0u8; 4]; size * size];
        let k = self.w as f64 / size as f64;
        for y in 0..size {
            for x in 0..size {
                let (sx0, sx1) = ((x as f64 * k) as usize, (((x + 1) as f64 * k).ceil() as usize).min(self.w));
                let (sy0, sy1) = ((y as f64 * k) as usize, (((y + 1) as f64 * k).ceil() as usize).min(self.h));
                let (mut r, mut g, mut b, mut a, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0);
                for sy in sy0..sy1.max(sy0 + 1) {
                    for sx in sx0..sx1.max(sx0 + 1) {
                        if let Some(p) = self.px.get(sy.min(self.h - 1) * self.w + sx.min(self.w - 1)) {
                            let al = p[3] as f64 / 255.0;
                            r += p[0] as f64 * al;
                            g += p[1] as f64 * al;
                            b += p[2] as f64 * al;
                            a += al;
                            n += 1.0;
                        }
                    }
                }
                if a > 0.0 && n > 0.0 {
                    out[y * size + x] = [(r / a) as u8, (g / a) as u8, (b / a) as u8, (a / n * 255.0) as u8];
                }
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    on: Vec<bool>,
}

impl Mask {
    pub fn at(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h && self.on[y as usize * self.w + x as usize]
    }

    pub fn ink(&self) -> usize {
        self.on.iter().filter(|b| **b).count()
    }

    pub fn arch() -> Self {
        let mut on = Vec::with_capacity(logo_mask::W * logo_mask::H);
        for r in logo_mask::ROWS.iter() {
            on.extend(r.bytes().map(|b| b == b'1'));
        }
        Mask { w: logo_mask::W, h: logo_mask::H, on }
    }

    /// Desenha com o cairo numa grade `w`x`h` com 4x de supersampling e vira bits (cobertura ≥ 50 %).
    fn draw(w: usize, h: usize, f: impl Fn(&Context, f64)) -> Self {
        const S: usize = 4;
        let surf = ImageSurface::create(Format::ARgb32, (w * S) as i32, (h * S) as i32).expect("superfície do cairo");
        {
            let cr = Context::new(&surf).expect("contexto do cairo");
            cr.scale(S as f64, S as f64);
            cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
            f(&cr, 1.0);
        }
        surf.flush();
        let stride = surf.stride() as usize;
        let mut surf = surf;
        let data = surf.data().expect("pixels");
        let mut on = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut cover = 0;
                for dy in 0..S {
                    for dx in 0..S {
                        // ARGB32 em little-endian: o byte do alfa é o 4º de cada pixel
                        if data[(y * S + dy) * stride + (x * S + dx) * 4 + 3] >= 128 {
                            cover += 1;
                        }
                    }
                }
                on[y * w + x] = cover >= S * S / 2;
            }
        }
        Mask { w, h, on }
    }

    /// A Nori como ÍCONE, desenhada direto na resolução do terminal (≈ 56x56 "pixels" para ~46x22 letras): cabeça com olhos, corpo
    /// em S na diagonal, quatro patas abertas com dedos e a cauda enrolada. Formas grossas de propósito: detalhe fino some na grade de letras.
    pub fn nori() -> Self {
        Mask::draw(56, 56, |cr, _| {
            use std::f64::consts::{PI, TAU};
            // eixo: cabeça (alto, esquerda) → corpo na diagonal → quadril → cauda que se enrola para a esquerda
            let ctrl: [(f64, f64); 9] = [(28.0, 6.0), (28.0, 13.0), (28.0, 21.0), (28.0, 29.0), (28.5, 36.0), (26.0, 42.0), (28.0, 47.0), (35.0, 50.0), (42.0, 49.0)];
            let catmull = |p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64| -> (f64, f64) {
                let f = |a: f64, b: f64, c: f64, d: f64| 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (-a + 3.0 * b - 3.0 * c + d) * t * t * t);
                (f(p0.0, p1.0, p2.0, p3.0), f(p0.1, p1.1, p2.1, p3.1))
            };
            let mut pts: Vec<(f64, f64)> = vec![];
            for i in 0..ctrl.len() - 1 {
                let p0 = ctrl[i.saturating_sub(1)];
                let p3 = ctrl[(i + 2).min(ctrl.len() - 1)];
                for k in 0..24 {
                    pts.push(catmull(p0, ctrl[i], ctrl[i + 1], p3, k as f64 / 24.0));
                }
            }
            pts.push(*ctrl.last().unwrap());
            let n = pts.len();
            // meia-largura ao longo do eixo (t de 0 a 1): focinho, cabeça larga, pescoço, tronco, quadril, cauda afinando
            let half = |t: f64| -> f64 {
                if t < 0.08 {
                    2.8 + 4.4 * (t / 0.08).powf(0.6)
                } else if t < 0.17 {
                    7.2 - 2.6 * (t - 0.08) / 0.09
                } else if t < 0.55 {
                    4.4 + 2.6 * (PI * (t - 0.16) / 0.39).sin()
                } else {
                    1.0 + 3.4 * (1.0 - (t - 0.55) / 0.45).powf(1.1)
                }
            };
            let frame = |i: usize| -> ((f64, f64), (f64, f64), (f64, f64)) {
                let a = pts[i.saturating_sub(1)];
                let b = pts[(i + 1).min(n - 1)];
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let l = (dx * dx + dy * dy).sqrt().max(1e-6);
                let tan = (dx / l, dy / l);
                (pts[i], tan, (-tan.1, tan.0))
            };
            let (mut left, mut right) = (vec![], vec![]);
            for i in 0..n {
                let (p, _, nrm) = frame(i);
                let w = half(i as f64 / (n - 1) as f64);
                left.push((p.0 + nrm.0 * w, p.1 + nrm.1 * w));
                right.push((p.0 - nrm.0 * w, p.1 - nrm.1 * w));
            }
            cr.move_to(left[0].0, left[0].1);
            for q in &left {
                cr.line_to(q.0, q.1);
            }
            for q in right.iter().rev() {
                cr.line_to(q.0, q.1);
            }
            cr.close_path();
            let _ = cr.fill();
            // patas
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_line_join(cairo::LineJoin::Round);
            let at = |t: f64| ((t * (n - 1) as f64).round() as usize).min(n - 1);
            let leg = |t: f64, side: f64, out1: f64, along1: f64, out2: f64, along2: f64, w: f64| {
                let (p, tan, nrm) = frame(at(t));
                let wd = half(t);
                let base = (p.0 + nrm.0 * side * (wd - 1.2), p.1 + nrm.1 * side * (wd - 1.2));
                let rel = |o: f64, a: f64| (base.0 + nrm.0 * side * o + tan.0 * a, base.1 + nrm.1 * side * o + tan.1 * a);
                let (e, wr) = (rel(out1, along1), rel(out2, along2));
                cr.set_line_width(w);
                cr.move_to(base.0, base.1);
                cr.line_to(e.0, e.1);
                cr.line_to(wr.0, wr.1);
                let _ = cr.stroke();
                // três dedos em leque a partir do pulso
                cr.set_line_width(w * 0.62);
                let dir = ((wr.0 - e.0), (wr.1 - e.1));
                let dl = (dir.0 * dir.0 + dir.1 * dir.1).sqrt().max(1e-6);
                let base_ang = dir.1.atan2(dir.0);
                for k in [-0.75, 0.0, 0.75] {
                    let ang = base_ang + k;
                    cr.move_to(wr.0, wr.1);
                    cr.line_to(wr.0 + ang.cos() * 4.4, wr.1 + ang.sin() * 4.4);
                    let _ = cr.stroke();
                }
                let _ = dl;
            };
            // dianteiras (à frente do tronco) e traseiras (no quadril): o "dentro" vai para a frente/para trás da iguana
            leg(0.255, -1.0, 9.0, -3.0, 14.0, 3.5, 3.8);
            leg(0.255, 1.0, 9.0, -3.0, 14.0, 3.5, 3.8);
            leg(0.50, -1.0, 10.0, 2.0, 15.0, 9.5, 4.2);
            leg(0.50, 1.0, 10.0, 2.0, 15.0, 9.5, 4.2);
            // buracos: olhos (grandes o bastante para aparecer em letras) e três manchas no dorso
            cr.set_operator(Operator::Clear);
            let (hp, _, hn) = frame(at(0.088));
            for s in [-1.0, 1.0] {
                cr.arc(hp.0 + hn.0 * s * 3.5, hp.1 + hn.1 * s * 3.5, 1.7, 0.0, TAU);
                let _ = cr.fill();
            }
            for t in [0.27, 0.36, 0.45] {
                let (bp, _, _) = frame(at(t));
                cr.arc(bp.0, bp.1, 1.5, 0.0, TAU);
                let _ = cr.fill();
            }
        })
    }

    /// Um pinguim genérico (para quem não é de nenhuma distribuição em particular).
    pub fn linux() -> Self {
        Mask::draw(60, 72, |cr, _| {
            let ellipse = |x: f64, y: f64, rx: f64, ry: f64, rot: f64| {
                let _ = cr.save();
                cr.translate(x, y);
                cr.rotate(rot);
                cr.scale(rx, ry);
                cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                let _ = cr.restore();
                let _ = cr.fill();
            };
            ellipse(30.0, 43.0, 17.0, 24.0, 0.0); // corpo
            ellipse(30.0, 17.0, 11.0, 11.5, 0.0); // cabeça
            ellipse(11.0, 41.0, 5.0, 14.0, 0.28); // asas
            ellipse(49.0, 41.0, 5.0, 14.0, -0.28);
            ellipse(21.0, 68.0, 8.5, 3.6, 0.0); // pés
            ellipse(39.0, 68.0, 8.5, 3.6, 0.0);
            cr.set_operator(Operator::Clear);
            ellipse(25.5, 15.0, 2.0, 2.4, 0.0); // olhos
            ellipse(34.5, 15.0, 2.0, 2.4, 0.0);
            ellipse(30.0, 22.0, 4.2, 2.0, 0.0); // bico
            ellipse(30.0, 49.0, 9.0, 14.0, 0.0); // barriga
        })
    }

    /// Máscara de uma imagem: alfa, se ela tiver transparência; senão tudo o que difere da cor do canto. Recorta, ajusta e vira bits.
    pub fn from_image(path: &Path) -> Result<Self> {
        let img = image::open(path).with_context(|| format!("não consegui abrir a imagem {}", path.display()))?.to_rgba8();
        let (iw, ih) = (img.width() as usize, img.height() as usize);
        if iw < 8 || ih < 8 || iw > 8000 || ih > 8000 {
            bail!("imagem com tamanho inadequado ({iw}x{ih}): use algo entre 8 e 8000 px");
        }
        let has_alpha = img.pixels().any(|p| p[3] < 250);
        let corner = img.get_pixel(0, 0).0;
        let dist = |p: &[u8; 4]| -> f64 { (0..3).map(|i| (p[i] as f64 - corner[i] as f64).abs()).sum::<f64>() / 3.0 };
        let cov = |p: &image::Rgba<u8>| -> f64 {
            if has_alpha { p[3] as f64 / 255.0 } else { (dist(&p.0) / 60.0).clamp(0.0, 1.0) }
        };
        // retângulo que contém a forma
        let (mut x0, mut y0, mut x1, mut y1) = (iw, ih, 0usize, 0usize);
        for (x, y, p) in img.enumerate_pixels() {
            if cov(p) >= 0.5 {
                x0 = x0.min(x as usize);
                y0 = y0.min(y as usize);
                x1 = x1.max(x as usize);
                y1 = y1.max(y as usize);
            }
        }
        if x1 <= x0 || y1 <= y0 {
            bail!("não achei nenhuma forma na imagem (use um logo com fundo transparente ou de cor lisa)");
        }
        let (bw, bh) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
        // cabe numa caixa de ~96 de altura / 80 de largura, mantendo a proporção
        let k = (96.0 / bh).min(80.0 / bw);
        let (tw, th) = (((bw * k).round() as usize).max(4), ((bh * k).round() as usize).max(4));
        let mut on = vec![false; tw * th];
        for ty in 0..th {
            for tx in 0..tw {
                // média da cobertura no bloco de origem
                let (sx0, sx1) = (x0 + (tx as f64 / k) as usize, (x0 + ((tx + 1) as f64 / k).ceil() as usize).min(x1 + 1));
                let (sy0, sy1) = (y0 + (ty as f64 / k) as usize, (y0 + ((ty + 1) as f64 / k).ceil() as usize).min(y1 + 1));
                let (mut sum, mut n) = (0.0, 0.0);
                for sy in sy0..sy1.max(sy0 + 1) {
                    for sx in sx0..sx1.max(sx0 + 1) {
                        if sx < iw && sy < ih {
                            sum += cov(img.get_pixel(sx as u32, sy as u32));
                            n += 1.0;
                        }
                    }
                }
                on[ty * tw + tx] = n > 0.0 && sum / n >= 0.5;
            }
        }
        let m = Mask { w: tw, h: th, on };
        if m.ink() < 40 {
            bail!("a forma ficou pequena demais depois de ajustar (imagem quase vazia?)");
        }
        Ok(m)
    }

    /// `spec`: nori | arch | linux | arquivo (usa `file`) | um caminho de imagem.
    pub fn from_spec(spec: &str, file: &str) -> Result<Self> {
        match spec.trim() {
            "" | "nori" => Ok(Mask::nori()),
            "arch" => Ok(Mask::arch()),
            "linux" | "tux" => Ok(Mask::linux()),
            "arquivo" | "custom" => {
                if file.trim().is_empty() {
                    bail!("fetch.logo = \"arquivo\" precisa de fetch.logo_file (o caminho da imagem)");
                }
                Mask::from_image(&crate::paths::expand(file.trim()))
            }
            other => Mask::from_image(&crate::paths::expand(other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii(m: &Mask) -> String {
        (0..m.h).map(|y| (0..m.w).map(|x| if m.at(x as i32, y as i32) { '#' } else { '.' }).collect::<String>() + "\n").collect()
    }

    /// Ferramenta de desenvolvimento: `cargo test --release mostrar_logos -- --ignored --nocapture` imprime os logos girando.
    #[test]
    #[ignore]
    fn mostrar_logos() {
        use crate::fetch::{Logo, render_with};
        println!("== máscara nori\n{}", ascii(&Mask::nori()));
        // imagem ampliada para olhar o desenho (/tmp/nori-mask.png)
        for (name, m) in [("nori", Mask::nori()), ("linux", Mask::linux())] {
            let mut img = image::RgbaImage::from_pixel((m.w * 8) as u32, (m.h * 8) as u32, image::Rgba([24, 24, 24, 255]));
            for y in 0..m.h * 8 {
                for x in 0..m.w * 8 {
                    if m.at((x / 8) as i32, (y / 8) as i32) {
                        img.put_pixel(x as u32, y as u32, image::Rgba([230, 200, 110, 255]));
                    }
                }
            }
            let _ = img.save(format!("/tmp/{name}-mask.png"));
        }
        for spec in ["nori", "linux"] {
            let logo = Logo::load(spec, "", "letras").unwrap();
            for yaw in [0.0f64, 0.62, 1.2, 1.57] {
                println!("== {spec} yaw {yaw}");
                for row in render_with(&logo, 46, 22, 0.0, yaw) {
                    println!("{}", row.iter().map(|c| if c.set { c.ch } else { ' ' }).collect::<String>());
                }
            }
        }
    }

    #[test]
    fn nori_e_um_lagarto_de_verdade() {
        let m = Mask::nori();
        assert_eq!((m.w, m.h), (56, 56));
        let ink = m.ink();
        assert!(ink > 700 && ink < 1700, "tinta = {ink}\n{}", ascii(&m));
        let row = |y: i32| (0..56).filter(|&x| m.at(x, y)).count();
        // cabeça no alto, patas bem abertas (largura grande nas linhas das patas), cauda embaixo
        assert!((8..14).all(|y| row(y) >= 6), "cabeça muito fina\n{}", ascii(&m));
        let span = |y: i32| -> i32 { let xs: Vec<i32> = (0..56).filter(|&x| m.at(x, y)).collect(); xs.last().unwrap_or(&0) - xs.first().unwrap_or(&0) };
        assert!((14..26).any(|y| span(y) >= 34), "patas dianteiras fechadas");
        assert!((30..44).any(|y| span(y) >= 34), "patas traseiras fechadas");
        assert!((44..54).any(|y| row(y) > 0), "sem cauda");
        // olhos: buracos dentro da cabeça; e simetria do tronco/patas (a cauda ondula, então só a metade de cima)
        let hole = (6..16).any(|y| (20..36).any(|x| !m.at(x, y) && m.at(x - 3, y) && m.at(x + 3, y)));
        assert!(hole, "sem olhos vazados\n{}", ascii(&m));
        let mismatch = (4..32).flat_map(|y| (0..28).map(move |x| (x, y))).filter(|&(x, y)| m.at(x, y) != m.at(55 - x, y)).count();
        assert!(mismatch < 90, "patas assimétricas: {mismatch}\n{}", ascii(&m));
    }

    #[test]
    fn outros_logos_validos() {
        let a = Mask::arch();
        assert_eq!((a.w, a.h), (95, 90));
        assert!(a.ink() > 1500 && a.ink() < 4500);
        let l = Mask::linux();
        assert!(l.ink() > 900 && l.ink() < 3200, "{}", ascii(&l));
        assert!(Mask::from_spec("tux", "").is_ok());
        assert!(Mask::from_spec("arquivo", "").is_err(), "arquivo sem caminho é erro");
        assert!(Mask::from_spec("/nao/existe.png", "").is_err());
    }

    #[test]
    fn imagem_propria_vira_mascara() {
        let d = std::env::temp_dir().join(format!("nori-logo-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // 1) fundo transparente: um círculo
        let mut png = image::RgbaImage::from_pixel(200, 200, image::Rgba([0, 0, 0, 0]));
        for y in 0..200 {
            for x in 0..200 {
                if ((x as f64 - 100.0).powi(2) + (y as f64 - 100.0).powi(2)).sqrt() < 70.0 {
                    png.put_pixel(x, y, image::Rgba([200, 30, 30, 255]));
                }
            }
        }
        let p1 = d.join("circulo.png");
        png.save(&p1).unwrap();
        let m = Mask::from_image(&p1).unwrap();
        assert!(m.h <= 96 && m.w <= 80 && m.ink() > 300, "{}x{} ink={}", m.w, m.h, m.ink());
        assert!(m.at(m.w as i32 / 2, m.h as i32 / 2) && !m.at(0, 0), "centro cheio, canto vazio");
        // 2) fundo branco liso com um quadrado azul (sem alfa)
        let mut jpg = image::RgbaImage::from_pixel(120, 80, image::Rgba([255, 255, 255, 255]));
        for y in 20..60 {
            for x in 30..90 {
                jpg.put_pixel(x, y, image::Rgba([10, 10, 200, 255]));
            }
        }
        let p2 = d.join("quadrado.png");
        jpg.save(&p2).unwrap();
        let m2 = Mask::from_image(&p2).unwrap();
        assert!(m2.w > m2.h, "proporção mantida: {}x{}", m2.w, m2.h);
        // o fundo branco liso foi descartado e a imagem recortada na forma: o quadrado ocupa a máscara toda
        assert!(m2.ink() * 10 >= m2.w * m2.h * 9, "o quadrado deveria encher a máscara ({} de {})", m2.ink(), m2.w * m2.h);
        // 3) vazia
        let p3 = d.join("vazia.png");
        image::RgbaImage::from_pixel(50, 50, image::Rgba([0, 0, 0, 0])).save(&p3).unwrap();
        assert!(Mask::from_image(&p3).is_err());
        // 4) não é imagem
        let p4 = d.join("texto.png");
        std::fs::write(&p4, "isto não é uma imagem").unwrap();
        assert!(Mask::from_image(&p4).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
