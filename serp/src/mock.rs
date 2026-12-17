// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Desktop em miniatura: mostra barra, gaps, bordas, transparência e cores das configurações.
use crate::{config::Settings, palette::Palette};
use ratatui::{buffer::Buffer, layout::Rect, style::Color, widgets::Widget};

type Rgb = (u8, u8, u8);

pub fn hex(c: &str) -> Option<Rgb> {
    let c = c.trim_start_matches('#');
    if c.len() < 6 {
        return None;
    }
    let n = u32::from_str_radix(&c[..6], 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 * t + y as f32 * (1.0 - t)).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

fn col(c: Rgb) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Focus {
    None,
    Bar,
    Launcher,
    Canvas,
}

pub struct Mock<'a> {
    pub s: &'a Settings,
    pub pal: &'a Palette,
    pub focus: Focus,
}

struct Canvas {
    w: i32,
    h: i32,
    bg: Vec<Rgb>,
    fg: Vec<Option<(char, Rgb)>>,
}

impl Canvas {
    fn idx(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| (y * self.w + x) as usize)
    }
    /// Pinta um retângulo misturando com o que já existe (alpha 0..1). `round` tira os 4 cantos.
    fn fill(&mut self, r: (i32, i32, i32, i32), c: Rgb, alpha: f32, round: bool) {
        let (x, y, w, h) = r;
        for j in y..y + h {
            for i in x..x + w {
                if round && w >= 4 && h >= 3 && ((i == x || i == x + w - 1) && (j == y || j == y + h - 1)) {
                    continue;
                }
                if let Some(k) = self.idx(i, j) {
                    self.bg[k] = blend(c, self.bg[k], alpha);
                    self.fg[k] = None;
                }
            }
        }
    }
    fn text(&mut self, x: i32, y: i32, s: &str, c: Rgb) {
        for (n, ch) in s.chars().enumerate() {
            if let Some(k) = self.idx(x + n as i32, y) {
                self.fg[k] = Some((ch, c));
            }
        }
    }
}

impl Widget for Mock<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 24 || area.height < 7 {
            return;
        }
        let p = |k: &str| self.pal.get(k).and_then(|h| hex(h)).unwrap_or((128, 128, 128));
        let (bgc, surface, text, subtext, outline) = (p("bg"), p("surface"), p("text"), p("subtext"), p("outline"));
        let (primary, secondary, tertiary, on_primary) = (p("primary"), p("secondary"), p("tertiary"), p("on_primary"));
        let s = self.s;

        // tela virtual 1920x1080 -> células (uma célula é ~2x mais alta que larga)
        let cw = (area.width as i32).min((area.height as i32) * 2 * 16 / 9);
        let ch = (cw * 9 / 32).max(5);
        let mut cv = Canvas { w: cw, h: ch, bg: vec![bgc; (cw * ch) as usize], fg: vec![None; (cw * ch) as usize] };
        let (sx, sy) = (cw as f32 / 1920.0, ch as f32 / 1080.0);
        let rect = |x: f32, y: f32, w: f32, h: f32| -> (i32, i32, i32, i32) {
            let (x0, y0) = ((x * sx).round() as i32, (y * sy).round() as i32);
            let (x1, y1) = (((x + w) * sx).round() as i32, ((y + h) * sy).round() as i32);
            (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
        };

        // "wallpaper": degradê diagonal entre as cores de destaque
        let (c1, c2, c3) = (blend(primary, bgc, 0.85), blend(secondary, bgc, 0.75), blend(tertiary, bgc, 0.65));
        for j in 0..ch {
            let t = j as f32 / ch as f32;
            for i in 0..cw {
                let u = i as f32 / cw as f32;
                let d = (u + t) / 2.0;
                let base = if d < 0.5 { blend(c2, c1, d * 2.0) } else { blend(c3, c2, (d - 0.5) * 2.0) };
                cv.bg[(j * cw + i) as usize] = base;
            }
        }

        // canvas: widgets fixos ATRÁS das janelas (desenhado antes delas, então aparece nos vãos
        // e através das janelas translúcidas)
        let draw_canvas = |cv: &mut Canvas| {
            let c = &s.canvas;
            let (cwp, chp) = crate::render::canvas_size(s);
            let side = if s.bar.enabled { s.bar.position.as_str() } else { "" };
            let res = |sd: &str| if side == sd { s.bar.margin as f32 + s.bar.width as f32 } else { 0.0 };
            let (mx, my) = (c.margin_x as f32, c.margin_y as f32);
            let (x0, y0) = match c.position.as_str() {
                "top-left" => (mx + res("left"), my + res("top")),
                "bottom-left" => (mx + res("left"), 1080.0 - chp - my - res("bottom")),
                "bottom-right" => (1920.0 - cwp - mx - res("right"), 1080.0 - chp - my - res("bottom")),
                "center" => ((1920.0 - cwp) / 2.0, (1080.0 - chp) / 2.0),
                _ => (1920.0 - cwp - mx - res("right"), my + res("top")),
            };
            let r = rect(x0, y0, cwp, chp);
            let op = c.opacity as f32 / 100.0;
            cv.fill(r, bgc, 0.55 * op, true);
            if self.focus == Focus::Canvas {
                for i in r.0..r.0 + r.2 {
                    cv.text(i, r.1, "─", tertiary);
                    cv.text(i, r.1 + r.3 - 1, "─", tertiary);
                }
            }
            let mut y = r.1 + 1;
            let x = r.0 + 2;
            if c.clock {
                cv.text(x, y, "12:34", primary);
                cv.text(x, y + 1, "seg, 30 nov", subtext);
                y += 3;
            }
            let stats: Vec<&str> = [("CPU", c.cpu), ("RAM", c.ram), ("DISCO", c.disk), ("TEMP", c.temp)].iter().filter(|(_, on)| *on).map(|(n, _)| *n).collect();
            if !stats.is_empty() {
                if c.style == "bars" {
                    for (i, n) in stats.iter().enumerate() {
                        cv.text(x, y + i as i32, &format!("{n:<5} ▰▰▰▱▱▱"), secondary);
                    }
                    y += stats.len() as i32;
                } else {
                    let mut xx = x;
                    for n in &stats {
                        cv.text(xx, y, "◔", primary);
                        cv.text(xx, y + 1, n, subtext);
                        xx += n.chars().count() as i32 + 2;
                    }
                    y += 2;
                }
            }
            if c.weather && s.weather.enabled && y < r.1 + r.3 - 1 {
                cv.text(x, y, "☀ 23°", tertiary);
            }
        };
        if s.canvas.enabled {
            draw_canvas(&mut cv);
        }

        // barra
        let (bt, m) = (s.bar.width as f32, s.bar.margin as f32);
        let len = s.bar.length.clamp(10, 100) as f32 / 100.0;
        let vertical = matches!(s.bar.position.as_str(), "left" | "right");
        let bar = match s.bar.position.as_str() {
            "right" => (1920.0 - m - bt, 1080.0 * (1.0 - len) / 2.0, bt, 1080.0 * len),
            "top" => (1920.0 * (1.0 - len) / 2.0, m, 1920.0 * len, bt),
            "bottom" => (1920.0 * (1.0 - len) / 2.0, 1080.0 - m - bt, 1920.0 * len, bt),
            _ => (m, 1080.0 * (1.0 - len) / 2.0, bt, 1080.0 * len),
        };

        // área dos tiles: tela menos a reserva da barra, depois o gap
        let (mut ax, mut ay, mut aw, mut ah) = (0.0f32, 0.0, 1920.0, 1080.0);
        if s.bar.enabled {
            let reserve = m + bt;
            match s.bar.position.as_str() {
                "right" => aw -= reserve,
                "top" => {
                    ay += reserve;
                    ah -= reserve
                }
                "bottom" => ah -= reserve,
                _ => {
                    ax += reserve;
                    aw -= reserve
                }
            }
        }
        let g = s.appearance.gap as f32;
        let colw = (aw - 3.0 * g) / 2.0;
        let rowh = (ah - 3.0 * g) / 2.0;
        let wins = [
            (rect(ax + g, ay + g, colw, ah - 2.0 * g), 0),
            (rect(ax + 2.0 * g + colw, ay + g, colw, rowh), 1),
            (rect(ax + 2.0 * g + colw, ay + 2.0 * g + rowh, colw, rowh), 2),
        ];
        let round = s.appearance.corner_radius >= 8;
        let bw = s.appearance.border_width > 0;
        let term_a = s.terminal.opacity as f32 / 100.0;
        let inact = s.appearance.inactive_opacity as f32 / 100.0;
        for (r, i) in wins {
            if s.appearance.shadows {
                cv.fill((r.0, r.1 + 1, r.2 + 1, r.3), (0, 0, 0), 0.30, round);
            }
            let border = if i == 0 { primary } else { outline };
            let (base, a) = match i {
                0 => (bgc, term_a),
                1 => (bgc, term_a * inact),
                _ => (surface, inact),
            };
            cv.fill(r, base, a, round && !bw);
            if bw && r.2 >= 3 && r.3 >= 3 {
                let (x0, y0, x1, y1) = (r.0, r.1, r.0 + r.2 - 1, r.1 + r.3 - 1);
                let (tl, tr, bl, br_) = if round { ('╭', '╮', '╰', '╯') } else { ('┌', '┐', '└', '┘') };
                let hl = |cv: &mut Canvas, x: i32, y: i32, ch: char| {
                    if let Some(k) = cv.idx(x, y) {
                        cv.fg[k] = Some((ch, border));
                    }
                };
                for x in x0 + 1..x1 {
                    hl(&mut cv, x, y0, '─');
                    hl(&mut cv, x, y1, '─');
                }
                for y in y0 + 1..y1 {
                    hl(&mut cv, x0, y, '│');
                    hl(&mut cv, x1, y, '│');
                }
                hl(&mut cv, x0, y0, tl);
                hl(&mut cv, x1, y0, tr);
                hl(&mut cv, x0, y1, bl);
                hl(&mut cv, x1, y1, br_);
            }
            let inner = if bw { (r.0 + 1, r.1 + 1, (r.2 - 2).max(1), (r.3 - 2).max(1)) } else { r };
            let (tx, ty) = (inner.0 + 1, inner.1);
            match i {
                0 => {
                    cv.text(tx, ty, "❯ serp", primary);
                    cv.text(tx, ty + 1, "  aparência", text);
                    cv.text(tx, ty + 2, "  fontes", subtext);
                }
                1 => cv.text(tx, ty, "❯ btop", subtext),
                _ => cv.text(tx, ty, "━━━━ ━━", outline),
            }
        }

        // na aba Canvas ele vai por cima, com contorno, para dar para ver onde fica
        if self.focus == Focus::Canvas && s.canvas.enabled {
            draw_canvas(&mut cv);
        }

        // barra desenhada por cima
        if s.bar.enabled {
            let mut br = rect(bar.0, bar.1, bar.2, bar.3);
            if vertical && br.2 < 2 {
                br.2 = 2;
            }
            if !vertical && br.3 < 2 {
                br.3 = 2;
            }
            if s.appearance.shadows {
                cv.fill((br.0, br.1 + 1, br.2, br.3), (0, 0, 0), 0.18, s.bar.radius >= 10);
            }
            cv.fill(br, bgc, s.bar.opacity as f32 / 100.0, s.bar.radius >= 10);
            let mo = &s.bar.modules;
            let (bx, by, bwc, bhc) = br;
            let mut items: Vec<(String, Rgb)> = vec![];
            let mut tail: Vec<(String, Rgb)> = vec![];
            if mo.power {
                items.push(("⏻".into(), subtext));
            }
            if mo.workspaces {
                if s.bar.workspace_style == "numbers" {
                    items.push(("1".into(), primary));
                    for n in 2..=4 {
                        items.push((n.to_string(), outline));
                    }
                } else {
                    items.push(("█".into(), primary));
                    for _ in 0..3 {
                        items.push(("•".into(), outline));
                    }
                }
            }
            if mo.media {
                items.push(("▶".into(), secondary));
            }
            if mo.clock {
                items.push(("12".into(), primary));
                items.push(("34".into(), text));
            }
            if mo.network {
                tail.push(("◆".into(), secondary));
            }
            if mo.bluetooth {
                tail.push(("●".into(), primary));
            }
            if mo.volume {
                tail.push(("♪".into(), primary));
            }
            if mo.battery {
                tail.push(("■".into(), tertiary));
            }
            if vertical {
                let cx = bx + (bwc - 1) / 2;
                let mut y = by + 1;
                for (g, c) in &items {
                    if y < by + bhc - 1 {
                        cv.text(cx - (g.chars().count() as i32 - 1) / 2, y, g, *c);
                    }
                    y += 1;
                }
                let mut y = by + bhc - 1 - tail.len() as i32;
                for (g, c) in &tail {
                    if y > by {
                        cv.text(cx, y, g, *c);
                    }
                    y += 1;
                }
            } else {
                let cy = by + (bhc - 1) / 2;
                let mut x = bx + 2;
                for (g, c) in &items {
                    cv.text(x, cy, g, *c);
                    x += g.chars().count() as i32 + 1;
                }
                let mut x = bx + bwc - 2 - 2 * tail.len() as i32;
                for (g, c) in &tail {
                    cv.text(x, cy, g, *c);
                    x += 2;
                }
            }
        }

        // launcher
        if self.focus == Focus::Launcher {
            let l = &s.launcher;
            let lh = 70.0 + 48.0 * l.lines.min(6) as f32;
            let lw = l.width as f32;
            let ly = match l.position.as_str() {
                "top" => 60.0,
                "bottom" => 1080.0 - lh - 60.0,
                _ => (1080.0 - lh) / 2.0,
            };
            let lr = rect((1920.0 - lw) / 2.0, ly, lw, lh);
            cv.fill((lr.0, lr.1 + 1, lr.2, lr.3), (0, 0, 0), 0.25, true);
            cv.fill(lr, bgc, l.opacity as f32 / 100.0, l.radius >= 10);
            cv.fill((lr.0 + 1, lr.1 + 1, lr.2 - 2, 1), surface, 1.0, false);
            cv.text(lr.0 + 2, lr.1 + 1, "Pesquise…", outline);
            for n in 0..(l.lines.min(6) as i32) {
                let y = lr.1 + 3 + n;
                if y >= lr.1 + lr.3 - 1 {
                    break;
                }
                if n == 0 {
                    cv.fill((lr.0 + 1, y, lr.2 - 2, 1), primary, 1.0, false);
                    cv.text(lr.0 + 3, y, "Firefox", on_primary);
                } else {
                    cv.text(lr.0 + 3, y, ["kitty", "Files", "Obsidian", "Spotify", "Settings"][(n as usize - 1) % 5], text);
                }
            }
        }

        // destaque do foco (contorno na barra)
        if self.focus == Focus::Bar && s.bar.enabled {
            let br = rect(bar.0, bar.1, bar.2.max(2.0 / sx), bar.3);
            for i in br.0 - 1..=br.0 + br.2 {
                for (j, ch) in [(br.1 - 1, '─'), (br.1 + br.3, '─')] {
                    cv.text(i, j, &ch.to_string(), tertiary);
                }
            }
        }

        // copia para o buffer, centralizado
        let ox = area.x as i32 + (area.width as i32 - cw) / 2;
        let oy = area.y as i32 + (area.height as i32 - ch) / 2;
        for j in 0..ch {
            for i in 0..cw {
                let k = (j * cw + i) as usize;
                let (x, y) = (ox + i, oy + j);
                if x < 0 || y < 0 || x >= buf.area.right() as i32 || y >= buf.area.bottom() as i32 {
                    continue;
                }
                let cell = &mut buf[(x as u16, y as u16)];
                cell.set_bg(col(cv.bg[k]));
                match cv.fg[k] {
                    Some((c, f)) => cell.set_char(c).set_fg(col(f)),
                    None => cell.set_char(' '),
                };
            }
        }
    }
}

/// Diagrama do layout de monitores (posição, tamanho lógico, escala, espelhamento).
pub struct MonitorsMock<'a> {
    pub layout: &'a [crate::display::Placed],
    pub pal: &'a Palette,
}

impl Widget for MonitorsMock<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 20 || area.height < 6 || self.layout.is_empty() {
            return;
        }
        let p = |k: &str| self.pal.get(k).and_then(|h| hex(h)).unwrap_or((128, 128, 128));
        let (bg, surface, hi, text, subtext, primary, tertiary) = (p("bg"), p("surface"), p("surface_hi"), p("text"), p("subtext"), p("primary"), p("tertiary"));
        let bw = self.layout.iter().map(|l| l.x as u32 + l.w).max().unwrap_or(1).max(1) as f32;
        let bh = self.layout.iter().map(|l| l.y as u32 + l.h).max().unwrap_or(1).max(1) as f32;
        // células de terminal são ~2x mais altas que largas
        let k = ((area.width.saturating_sub(4)) as f32 / bw).min((area.height.saturating_sub(2)) as f32 * 2.0 / bh);
        let (tw, th) = ((bw * k) as i32, (bh * k / 2.0) as i32);
        let (ox, oy) = (area.x as i32 + (area.width as i32 - tw) / 2, area.y as i32 + (area.height as i32 - th) / 2);
        let mut put = |x: i32, y: i32, c: char, fg: Rgb, bgc: Option<Rgb>| {
            if x < area.x as i32 || y < area.y as i32 || x >= area.right() as i32 || y >= area.bottom() as i32 {
                return;
            }
            let cell = &mut buf[(x as u16, y as u16)];
            cell.set_char(c).set_fg(col(fg));
            if let Some(b) = bgc {
                cell.set_bg(col(b));
            }
        };
        for (i, l) in self.layout.iter().enumerate() {
            let (x0, y0) = (ox + (l.x as f32 * k) as i32, oy + (l.y as f32 * k / 2.0) as i32);
            let (w, h) = (((l.w as f32 * k) as i32).max(10), ((l.h as f32 * k / 2.0) as i32).max(3));
            // espelhos são deslocados 1 célula para dar para ver que há duas telas
            let (x0, y0) = if l.mirror_of.is_some() { (x0 + 1, y0 + 1) } else { (x0, y0) };
            let fill = if l.primary { blend(primary, bg, 0.30) } else { blend(tertiary, surface, 0.18) };
            let edge = if l.primary { primary } else if l.mirror_of.is_some() { tertiary } else { hi };
            let edge = if i == 0 && !l.primary { subtext } else { edge };
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    let ch = if y == y0 || y == y0 + h - 1 {
                        if x == x0 || x == x0 + w - 1 { if y == y0 { if x == x0 { '╭' } else { '╮' } } else if x == x0 { '╰' } else { '╯' } } else { '─' }
                    } else if x == x0 || x == x0 + w - 1 {
                        '│'
                    } else {
                        ' '
                    };
                    put(x, y, ch, edge, Some(fill));
                }
            }
            let write = |put: &mut dyn FnMut(i32, i32, char, Rgb, Option<Rgb>), row: i32, s: &str, c: Rgb| {
                for (n, ch) in s.chars().enumerate() {
                    if (n as i32) < w - 2 {
                        put(x0 + 1 + n as i32, y0 + row, ch, c, None);
                    }
                }
            };
            write(&mut put, 1, &format!("{}{}", l.name, if l.primary { " ★" } else { "" }), text);
            if h > 3 {
                write(&mut put, 2, &format!("{}x{} · {}%", l.w, l.h, l.zoom), subtext);
            }
            if h > 4 {
                if let Some(m) = &l.mirror_of {
                    write(&mut put, 3, &format!("espelha {m}"), tertiary);
                }
            }
        }
    }
}

/// Demonstração animada do movimento: gráfico da curva + janelas abrindo e fechando em loop,
/// usando exatamente a curva, o estilo, a escala e a duração configurados.
pub struct MotionDemo<'a> {
    pub m: &'a crate::config::Motion,
    pub on: bool,
    /// segundos desde o início (a animação se repete sozinha)
    pub t: f32,
    pub pal: &'a Palette,
}

impl Widget for MotionDemo<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 30 || area.height < 14 {
            return;
        }
        let p = |k: &str| self.pal.get(k).and_then(|h| hex(h)).unwrap_or((128, 128, 128));
        let (bg, surface, text, subtext, outline, primary, tertiary) = (p("bg"), p("surface"), p("text"), p("subtext"), p("outline"), p("primary"), p("tertiary"));
        let m = self.m;
        let mut put = |x: i32, y: i32, ch: char, fg: Rgb, bgc: Option<Rgb>| {
            if x < area.x as i32 || y < area.y as i32 || x >= area.right() as i32 || y >= area.bottom() as i32 {
                return;
            }
            let c = &mut buf[(x as u16, y as u16)];
            c.set_char(ch).set_fg(col(fg));
            if let Some(b) = bgc {
                c.set_bg(col(b));
            }
        };
        let text_at = |put: &mut dyn FnMut(i32, i32, char, Rgb, Option<Rgb>), x: i32, y: i32, s: &str, fg: Rgb| {
            for (i, ch) in s.chars().enumerate() {
                put(x + i as i32, y, ch, fg, None);
            }
        };
        if !self.on {
            text_at(&mut put, area.x as i32 + 2, area.y as i32 + 1, "Animações desligadas — ligue em 'Animações ligadas'.", subtext);
            return;
        }
        let curve = crate::motion::bezier_of(m);
        let (ax, ay, aw, ah) = (area.x as i32, area.y as i32, area.width as i32, area.height as i32);

        // ── gráfico da curva ──
        let plot_h = (ah * 2 / 5).clamp(7, ah - 9);
        text_at(&mut put, ax + 1, ay, &format!("curva {} · tempo →  valor ↑", m.curve), subtext);
        let (px, py, pw, ph) = (ax + 1, ay + 1, aw - 2, plot_h);
        let (lo, hi) = (-0.35f32, 1.4f32);
        let row_of = |y: f32| (((hi - y) / (hi - lo)) * (ph - 1) as f32).round().clamp(0.0, (ph - 1) as f32) as i32;
        for (val, ch) in [(0.0f32, '┄'), (1.0, '┄')] {
            for c in 0..pw {
                put(px + c, py + row_of(val), ch, outline, None);
            }
        }
        for c in 0..pw {
            let y = crate::motion::eval(curve, c as f32 / (pw - 1).max(1) as f32);
            put(px + c, py + row_of(y), '●', primary, None);
        }
        // cursor: posição atual na curva
        let dur_open = crate::motion::secs(m.open_ms, m.speed);
        let period = dur_open + 0.8;
        let phase = self.t % period;
        let cx = ((phase / dur_open).min(1.0) * (pw - 1) as f32) as i32;
        put(px + cx, py + row_of(crate::motion::eval(curve, (phase / dur_open).min(1.0))), '◆', tertiary, None);

        // ── janelinhas: abrir e fechar ──
        let dy0 = py + ph + 1;
        let dh = ay + ah - dy0 - 2;
        if dh < 5 {
            return;
        }
        let half = (aw - 3) / 2;
        let demos = [("abrir", false, m.open, &m.open_style, m.open_ms, m.open_scale), ("fechar", true, m.close, &m.close_style, m.close_ms, m.close_scale)];
        for (n, (label, closing, enabled, style, ms, scale)) in demos.into_iter().enumerate() {
            let x0 = ax + 1 + n as i32 * (half + 1);
            let dur = crate::motion::secs(ms, m.speed);
            text_at(&mut put, x0, dy0, &format!("{label} · {style} · {:.0} ms", dur * 1000.0), if enabled { text } else { outline });
            let (bx, by, bw, bh) = (x0 + 1, dy0 + 1, half - 2, dh - 1);
            // moldura da "tela"
            for y in by..by + bh {
                for x in bx..bx + bw {
                    put(x, y, ' ', outline, Some(blend(surface, bg, 0.5)));
                }
            }
            if !enabled {
                text_at(&mut put, bx + 2, by + bh / 2, "desligado", outline);
                continue;
            }
            // abrir: anima e segura a janela visível; fechar: mostra a janela um instante, anima e some
            let hold = if closing { 0.5 } else { 0.0 };
            let ph = (((self.t % (dur + 1.3)) - hold).max(0.0) / dur).min(1.0);
            let q = crate::motion::eval(curve, ph);
            let sc_end = scale.clamp(30, 100) as f32 / 100.0;
            let (mut sc, alpha_raw) = (1.0f32, if closing { 1.0 - q } else { q });
            let (mut dx, mut dy) = (0.0f32, 0.0f32);
            let dist = (m.slide_px as f32) * (bw as f32 / 400.0);
            match style.as_str() {
                "fade" => {}
                "zoom" => sc = if closing { 1.0 + (sc_end - 1.0) * q } else { sc_end + (1.0 - sc_end) * q },
                st => {
                    let (axis_x, sign) = match st {
                        "slide-up" => (false, 1.0),
                        "slide-down" => (false, -1.0),
                        "slide-left" => (true, 1.0),
                        _ => (true, -1.0),
                    };
                    let off = if closing { -sign * dist * q } else { sign * dist * (1.0 - q) };
                    if axis_x { dx = off } else { dy = off / 2.0 }
                }
            }
            let alpha = alpha_raw.clamp(0.0, 1.0);
            let (w, h) = ((bw as f32 * 0.55 * sc).max(2.0) as i32, (bh as f32 * 0.7 * sc).max(2.0) as i32);
            let (cx, cy) = (bx + bw / 2 + dx as i32, by + bh / 2 + dy as i32);
            let (wx, wy) = (cx - w / 2, cy - h / 2);
            let fill = blend(blend(primary, bg, 0.25), blend(surface, bg, 0.5), alpha);
            for y in wy.max(by)..(wy + h).min(by + bh) {
                for x in wx.max(bx)..(wx + w).min(bx + bw) {
                    let edge = y == wy || y == wy + h - 1 || x == wx || x == wx + w - 1;
                    put(x, y, if edge { '·' } else { ' ' }, blend(primary, fill, alpha), Some(fill));
                }
            }
        }
    }
}
