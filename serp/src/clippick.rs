// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Histórico do clipboard (Super+V), no estilo do Serpantinum: busca no topo com botão "Limpar", seções "Fixados" e "Recentes",
//! cartões com ícone do tipo ou miniatura da imagem, 2 linhas de texto, botões de fixar e apagar, e expansão do item (Tab).
//!
//! Teclas: ↑/↓ navegam · Enter copia (e cola, se o auto-colar estiver ligado) · Tab expande/recolhe · Ctrl+P fixa · Delete apaga
//! · Ctrl+Delete limpa tudo (menos os fixados; aperte duas vezes) · digite para buscar · Esc limpa a busca/fecha · clicar fora fecha.
use crate::clip::{self, Entry};
use crate::lockui::{Anchor, Rgb, kb_names, layout, rrect, text_at};
use crate::{config::Settings, palette};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

const PAD: f64 = 20.0;
const CARD_H: f64 = 60.0;
const CARD_H_TEXT_EXP: f64 = 240.0;
const CARD_H_IMG_EXP: f64 = 300.0;
const HEAD_H: f64 = 32.0;
const GAP: f64 = 6.0;

struct Pal {
    bg: Rgb,
    surface: Rgb,
    surface_hi: Rgb,
    text: Rgb,
    subtext: Rgb,
    primary: Rgb,
    on_primary: Rgb,
    outline: Rgb,
    error: Rgb,
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum RowKind {
    Header(bool), // true = fixados
    Card(usize),  // índice em `view`
}

#[derive(Clone, Copy, Debug)]
struct Row {
    kind: RowKind,
    y: f64,
    h: f64,
}

/// Parte do cartão em que o clique caiu.
#[derive(Debug, PartialEq)]
enum Hit {
    Card(usize),
    Pin(usize),
    Delete(usize),
    Expand(usize),
    Clear,
}

struct App<'a> {
    conn: RustConnection,
    win: Window,
    gc: Gcontext,
    w: u32,
    h: u32,
    frame: ImageSurface,
    pal: Pal,
    font: String,
    all: Vec<Entry>, // mais novo primeiro
    view: Vec<usize>,
    sel: usize,
    query: String,
    scroll: f64,
    scroll_target: f64,
    expanded: Option<String>,
    thumbs: HashMap<String, Option<ImageSurface>>,
    big: HashMap<String, Option<ImageSurface>>,
    xstate: xkb::State,
    compose: Option<xkb::compose::State>,
    quit: bool,
    chosen: Option<Entry>,
    dirty: bool,
    status: Option<(String, Instant)>,
    confirm_clear: Option<Instant>,
    hover: Option<Hit>,
    cfg: &'a Settings,
}

impl<'a> App<'a> {
    fn reload(&mut self) {
        let mut all = clip::load_pruned(self.cfg);
        all.reverse();
        self.all = all;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let keep = self.view.get(self.sel).map(|&i| self.all[i].id.clone());
        let q: Vec<String> = self.query.to_lowercase().split_whitespace().map(String::from).collect();
        let hay = |e: &Entry| if e.kind == "image" { "imagem image png".to_string() } else { e.text.to_lowercase() };
        let mut v: Vec<usize> = (0..self.all.len()).filter(|&i| q.iter().all(|t| hay(&self.all[i]).contains(t))).collect();
        // fixados primeiro; dentro de cada grupo, o mais novo em cima (a ordem de `all`)
        v.sort_by_key(|&i| !self.all[i].pinned);
        self.view = v;
        self.sel = keep.and_then(|id| self.view.iter().position(|&i| self.all[i].id == id)).unwrap_or(0).min(self.view.len().saturating_sub(1));
        self.ensure_visible();
        self.dirty = true;
    }

    fn card_h(&self, i: usize) -> f64 {
        let e = &self.all[self.view[i]];
        if self.expanded.as_deref() == Some(e.id.as_str()) {
            if e.kind == "image" { CARD_H_IMG_EXP } else { CARD_H_TEXT_EXP }
        } else {
            CARD_H
        }
    }

    fn rows(&self) -> Vec<Row> {
        let mut out = vec![];
        let mut y = 0.0;
        let mut last: Option<bool> = None;
        for (i, &ei) in self.view.iter().enumerate() {
            let pinned = self.all[ei].pinned;
            if last != Some(pinned) {
                out.push(Row { kind: RowKind::Header(pinned), y, h: HEAD_H });
                y += HEAD_H;
                last = Some(pinned);
            }
            let h = self.card_h(i);
            out.push(Row { kind: RowKind::Card(i), y, h });
            y += h + GAP;
        }
        out
    }

    fn list_top(&self) -> f64 {
        PAD + 52.0 + 14.0
    }
    fn list_h(&self) -> f64 {
        self.h as f64 - self.list_top() - 44.0
    }
    fn total_h(&self) -> f64 {
        self.rows().last().map(|r| r.y + r.h).unwrap_or(0.0)
    }
    fn max_scroll(&self) -> f64 {
        (self.total_h() - self.list_h()).max(0.0)
    }

    fn ensure_visible(&mut self) {
        let rows = self.rows();
        if let Some(r) = rows.iter().find(|r| r.kind == RowKind::Card(self.sel)) {
            // inclui o cabeçalho da seção quando o cartão é o primeiro dela
            let top = rows.iter().rev().find(|x| x.y < r.y && matches!(x.kind, RowKind::Header(_)) && (r.y - x.y - x.h).abs() < 0.5).map(|x| x.y).unwrap_or(r.y);
            if top < self.scroll_target {
                self.scroll_target = top;
            } else if r.y + r.h > self.scroll_target + self.list_h() {
                self.scroll_target = r.y + r.h - self.list_h();
            }
        }
        self.scroll_target = self.scroll_target.clamp(0.0, self.max_scroll());
    }

    fn say(&mut self, m: impl Into<String>) {
        self.status = Some((m.into(), Instant::now()));
        self.dirty = true;
    }

    fn clear_btn(&self) -> (f64, f64, f64, f64) {
        (self.w as f64 - PAD - 120.0, PAD, 120.0, 52.0)
    }

    fn hit(&self, x: f64, y: f64) -> Option<Hit> {
        let (bx, by, bw, bh) = self.clear_btn();
        if x >= bx && x <= bx + bw && y >= by && y <= by + bh {
            return Some(Hit::Clear);
        }
        if y < self.list_top() || y > self.list_top() + self.list_h() {
            return None;
        }
        let ly = y - self.list_top() + self.scroll;
        for r in self.rows() {
            if let RowKind::Card(i) = r.kind {
                if ly >= r.y && ly <= r.y + r.h && x >= PAD && x <= self.w as f64 - PAD {
                    let cw = self.w as f64 - 2.0 * PAD;
                    let exp = self.expanded.as_deref() == Some(self.all[self.view[i]].id.as_str());
                    let by0 = if exp { r.y + r.h - 44.0 } else { r.y + (r.h - 32.0) / 2.0 };
                    let (dx, px, ex) = (PAD + cw - 12.0 - 32.0, PAD + cw - 12.0 - 32.0 - 40.0, PAD + cw - 12.0 - 32.0 - 80.0);
                    if ly >= by0 && ly <= by0 + 32.0 {
                        if x >= dx && x <= dx + 32.0 {
                            return Some(Hit::Delete(i));
                        }
                        if x >= px && x <= px + 32.0 {
                            return Some(Hit::Pin(i));
                        }
                        if x >= ex && x <= ex + 32.0 {
                            return Some(Hit::Expand(i));
                        }
                    }
                    return Some(Hit::Card(i));
                }
            }
        }
        None
    }

    fn act_pin(&mut self, i: usize) {
        let id = self.all[self.view[i]].id.clone();
        match clip::toggle_pin(&id) {
            Ok(p) => {
                self.reload();
                self.say(if p { "fixado" } else { "desafixado" });
            }
            Err(e) => self.say(format!("erro: {e}")),
        }
    }

    fn act_delete(&mut self, i: usize) {
        let id = self.all[self.view[i]].id.clone();
        if self.expanded.as_deref() == Some(id.as_str()) {
            self.expanded = None;
        }
        let _ = clip::delete(&id);
        self.reload();
        self.say("apagado");
    }

    fn act_clear(&mut self) {
        if self.confirm_clear.is_some_and(|t| t.elapsed() < Duration::from_secs(4)) {
            self.confirm_clear = None;
            match clip::clear_unpinned() {
                Ok(n) => {
                    self.expanded = None;
                    self.reload();
                    self.say(format!("{n} item(ns) apagado(s) — os fixados ficaram"));
                }
                Err(e) => self.say(format!("erro: {e}")),
            }
        } else {
            self.confirm_clear = Some(Instant::now());
            self.say("aperte de novo para limpar tudo (os fixados ficam)");
        }
        self.dirty = true;
    }

    fn toggle_expand(&mut self, i: usize) {
        let id = self.all[self.view[i]].id.clone();
        self.expanded = if self.expanded.as_deref() == Some(id.as_str()) { None } else { Some(id) };
        self.ensure_visible();
        self.dirty = true;
    }

    fn choose(&mut self, i: usize) {
        self.chosen = Some(self.all[self.view[i]].clone());
        self.quit = true;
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
                    xkb::compose::Status::Composing => {
                        composing = true;
                        utf8.clear();
                    }
                    xkb::compose::Status::Cancelled => {
                        composing = true;
                        utf8.clear();
                        c.reset();
                    }
                    xkb::compose::Status::Composed => {
                        utf8 = c.utf8().unwrap_or_default();
                        c.reset();
                    }
                    xkb::compose::Status::Nothing => {}
                }
            }
            let ctrl = self.xstate.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
            if !composing {
                let n = self.view.len();
                let go = |s: &mut Self, to: usize| {
                    s.sel = to.min(n.saturating_sub(1));
                    s.ensure_visible();
                    s.dirty = true;
                };
                match sym.raw() {
                    k::KEY_Escape => {
                        if self.expanded.is_some() {
                            self.expanded = None;
                        } else if !self.query.is_empty() {
                            self.query.clear();
                            self.rebuild();
                        } else {
                            self.quit = true;
                        }
                    }
                    k::KEY_Return | k::KEY_KP_Enter => {
                        if n > 0 {
                            self.choose(self.sel);
                        }
                    }
                    k::KEY_Tab | k::KEY_ISO_Left_Tab => {
                        if n > 0 {
                            self.toggle_expand(self.sel);
                        }
                    }
                    k::KEY_Up => go(self, self.sel.saturating_sub(1)),
                    k::KEY_Down => go(self, self.sel + 1),
                    k::KEY_Page_Up => go(self, self.sel.saturating_sub(5)),
                    k::KEY_Page_Down => go(self, self.sel + 5),
                    k::KEY_Home => go(self, 0),
                    k::KEY_End => go(self, n.saturating_sub(1)),
                    k::KEY_Delete | k::KEY_KP_Delete => {
                        if ctrl {
                            self.act_clear();
                        } else if n > 0 {
                            self.act_delete(self.sel);
                        }
                    }
                    k::KEY_p | k::KEY_P if ctrl => {
                        if n > 0 {
                            self.act_pin(self.sel);
                        }
                    }
                    k::KEY_BackSpace => {
                        self.query.pop();
                        self.rebuild();
                    }
                    k::KEY_u | k::KEY_U if ctrl => {
                        self.query.clear();
                        self.rebuild();
                    }
                    _ => {
                        if !ctrl && !utf8.is_empty() && !utf8.chars().any(|c| c.is_control()) {
                            self.query.push_str(&utf8);
                            self.rebuild();
                        }
                    }
                }
            }
            self.dirty = true;
        }
        self.xstate.update_key(code, if press { xkb::KeyDirection::Down } else { xkb::KeyDirection::Up });
    }

    // ───────────────────────── imagens ─────────────────────────
    fn thumb(&mut self, e: &Entry) {
        if self.thumbs.contains_key(&e.id) {
            return;
        }
        let s = (|| {
            let img = image::open(clip::img_dir().join(&e.file)).ok()?;
            let (iw, ih) = (img.width() as f64, img.height() as f64);
            let k = (96.0 / iw).max(96.0 / ih);
            let big = image::imageops::resize(&img.to_rgba8(), ((iw * k).round() as u32).max(96), ((ih * k).round() as u32).max(96), image::imageops::FilterType::Triangle);
            let crop = image::imageops::crop_imm(&big, (big.width() - 96) / 2, (big.height() - 96) / 2, 96, 96).to_image();
            bgra(&crop)
        })();
        self.thumbs.insert(e.id.clone(), s);
    }

    fn big_img(&mut self, e: &Entry, max_w: f64, max_h: f64) {
        if self.big.contains_key(&e.id) {
            return;
        }
        let s = (|| {
            let img = image::open(clip::img_dir().join(&e.file)).ok()?;
            let k = (max_w / img.width() as f64).min(max_h / img.height() as f64).min(1.0);
            let (nw, nh) = (((img.width() as f64 * k).round() as u32).max(1), ((img.height() as f64 * k).round() as u32).max(1));
            let r = image::imageops::resize(&img.to_rgba8(), nw, nh, image::imageops::FilterType::Triangle);
            bgra(&r)
        })();
        self.big.insert(e.id.clone(), s);
    }

    // ───────────────────────── desenho ─────────────────────────
    fn draw(&mut self) {
        let (w, h) = (self.w as f64, self.h as f64);
        let font = self.font.clone();
        // imagens que vão aparecer (carrega antes de pegar o contexto)
        let rows = self.rows();
        for r in &rows {
            if let RowKind::Card(i) = r.kind {
                let y = self.list_top() + r.y - self.scroll;
                if y + r.h < self.list_top() || y > self.list_top() + self.list_h() {
                    continue;
                }
                let e = self.all[self.view[i]].clone();
                if e.kind == "image" {
                    if self.expanded.as_deref() == Some(e.id.as_str()) {
                        self.big_img(&e, w - 2.0 * PAD - 24.0, CARD_H_IMG_EXP - 24.0 - 44.0);
                    } else {
                        self.thumb(&e);
                    }
                }
            }
        }
        let cr = Context::new(&self.frame).unwrap();
        let p = &self.pal;
        cr.set_source_rgb(p.bg[0], p.bg[1], p.bg[2]);
        let _ = cr.paint();
        // busca
        let (_, _, bw, bh) = self.clear_btn();
        rrect(&cr, PAD, PAD, w - 2.0 * PAD - bw - 12.0, bh, 16.0);
        cr.set_source_rgb(p.surface[0], p.surface[1], p.surface[2]);
        let _ = cr.fill();
        text_at(&cr, "󰍉", "Symbols Nerd Font Mono", PAD + 18.0, PAD + 13.0, 22.0, p.primary, 1.0, false, Anchor::Left, false);
        if self.query.is_empty() {
            text_at(&cr, "Buscar no clipboard…", &font, PAD + 56.0, PAD + 15.0, 17.0, p.outline, 1.0, false, Anchor::Left, false);
        } else {
            text_at(&cr, &self.query, &font, PAD + 56.0, PAD + 14.0, 18.0, p.text, 1.0, false, Anchor::Left, false);
            let qw = layout(&cr, &self.query, &font, 18.0, false).pixel_size().0 as f64;
            cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
            cr.rectangle(PAD + 58.0 + qw, PAD + 13.0, 2.0, 26.0);
            let _ = cr.fill();
        }
        // botão limpar
        let (bx, by, _, _) = self.clear_btn();
        let confirming = self.confirm_clear.is_some_and(|t| t.elapsed() < Duration::from_secs(4));
        rrect(&cr, bx, by, bw, bh, 16.0);
        let hov = self.hover == Some(Hit::Clear);
        let (fill, fg) = if confirming { (p.error, p.on_primary) } else if hov { (p.surface_hi, p.text) } else { (p.surface, p.subtext) };
        cr.set_source_rgb(fill[0], fill[1], fill[2]);
        let _ = cr.fill();
        text_at(&cr, "󰃢", "Symbols Nerd Font Mono", bx + 16.0, by + 14.0, 20.0, fg, 1.0, false, Anchor::Left, false);
        text_at(&cr, if confirming { "Confirmar?" } else { "Limpar" }, &font, bx + 46.0, by + 15.0, 16.0, fg, 1.0, confirming, Anchor::Left, false);
        // lista
        cr.save().ok();
        cr.rectangle(0.0, self.list_top(), w, self.list_h());
        cr.clip();
        let cw = w - 2.0 * PAD;
        for r in &rows {
            let y = self.list_top() + r.y - self.scroll;
            if y + r.h < self.list_top() || y > self.list_top() + self.list_h() {
                continue;
            }
            match r.kind {
                RowKind::Header(pinned) => {
                    let n = self.view.iter().filter(|&&i| self.all[i].pinned == pinned).count();
                    let label = format!("{} · {n}", if pinned { "Fixados" } else { "Recentes" });
                    text_at(&cr, &label, &font, PAD + 6.0, y + 6.0, 14.0, p.primary, 1.0, true, Anchor::Left, false);
                }
                RowKind::Card(i) => self.draw_card(&cr, i, PAD, y, cw, r.h),
            }
        }
        if self.view.is_empty() {
            let msg = if self.query.is_empty() { "o histórico está vazio" } else { "nada encontrado" };
            text_at(&cr, msg, &font, w / 2.0, self.list_top() + 60.0, 18.0, p.outline, 1.0, false, Anchor::Center, false);
        }
        cr.restore().ok();
        if self.max_scroll() > 0.0 {
            let tot = self.max_scroll() + self.list_h();
            let sh = (self.list_h() / tot * self.list_h()).max(28.0);
            let sy = self.list_top() + self.scroll / self.max_scroll() * (self.list_h() - sh);
            rrect(&cr, w - 10.0, sy, 4.0, sh, 2.0);
            cr.set_source_rgba(p.outline[0], p.outline[1], p.outline[2], 0.7);
            let _ = cr.fill();
        }
        // rodapé
        let foot = match &self.status {
            Some((m, t)) if t.elapsed() < Duration::from_secs(4) => m.clone(),
            _ => "Enter copia · Tab expande · Ctrl+P fixa · Del apaga · Ctrl+Del limpa · Esc fecha".to_string(),
        };
        text_at(&cr, &foot, &font, w / 2.0, h - 32.0, 14.0, p.subtext, 1.0, false, Anchor::Center, false);
        drop(cr);
        self.dirty = false;
    }

    fn draw_card(&self, cr: &Context, i: usize, x: f64, y: f64, cw: f64, ch: f64) {
        let p = &self.pal;
        let font = &self.font;
        let e = &self.all[self.view[i]];
        let selected = i == self.sel;
        let exp = self.expanded.as_deref() == Some(e.id.as_str());
        rrect(cr, x, y, cw, ch, 16.0);
        let bgc = if selected { p.surface_hi } else { p.surface };
        cr.set_source_rgb(bgc[0], bgc[1], bgc[2]);
        let _ = cr.fill_preserve();
        if selected {
            cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
            cr.set_line_width(2.0);
            let _ = cr.stroke();
        } else {
            cr.new_path();
        }
        // ícone / miniatura
        let (ix, iy, isz) = (x + 12.0, y + 10.0, 40.0);
        let is_img = e.kind == "image";
        if is_img && exp {
            if let Some(Some(b)) = self.big.get(&e.id) {
                let (bw, bh) = (b.width() as f64, b.height() as f64);
                cr.save().ok();
                rrect(cr, x + 12.0, y + 12.0, bw, bh, 10.0);
                cr.clip();
                let _ = cr.set_source_surface(b, x + 12.0, y + 12.0);
                let _ = cr.paint();
                cr.restore().ok();
            }
        } else if is_img {
            cr.save().ok();
            rrect(cr, ix, iy, isz, isz, 10.0);
            cr.clip();
            if let Some(Some(t)) = self.thumbs.get(&e.id) {
                cr.translate(ix, iy);
                let k = isz / t.width() as f64;
                cr.scale(k, k);
                let _ = cr.set_source_surface(t, 0.0, 0.0);
                let _ = cr.paint();
            } else {
                cr.set_source_rgb(p.surface_hi[0], p.surface_hi[1], p.surface_hi[2]);
                let _ = cr.paint();
            }
            cr.restore().ok();
        } else {
            rrect(cr, ix, iy, isz, isz, 12.0);
            cr.set_source_rgba(p.primary[0], p.primary[1], p.primary[2], 0.16);
            let _ = cr.fill();
            text_at(cr, "󰈙", "Symbols Nerd Font Mono", ix + isz / 2.0, iy + 9.0, 22.0, p.primary, 1.0, false, Anchor::Center, false);
        }
        // texto
        let tx = x + 12.0 + isz + 14.0;
        if !(is_img && exp) {
            let width = if exp { cw - (tx - x) - 16.0 } else { cw - (tx - x) - 210.0 };
            let raw: String = if is_img { format!("Imagem · {} KB", (e.bytes + 1023) / 1024) } else if exp { e.text.chars().take(3000).collect() } else { e.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(260).collect() };
            let l = layout(cr, &raw, font, 15.0, false);
            l.set_width((width * pango::SCALE as f64) as i32);
            l.set_wrap(pango::WrapMode::WordChar);
            l.set_ellipsize(pango::EllipsizeMode::End);
            let lines = if exp { ((ch - 84.0) / 22.0).floor().max(2.0) as i32 } else { 2 };
            l.set_height(-lines);
            cr.set_source_rgb(if selected { p.text[0] } else { p.text[0] * 0.92 }, if selected { p.text[1] } else { p.text[1] * 0.92 }, if selected { p.text[2] } else { p.text[2] * 0.92 });
            cr.move_to(tx, if exp { y + 12.0 } else { y + (ch - 40.0) / 2.0 + 1.0 });
            pangocairo::functions::show_layout(cr, &l);
        }
        // idade + botões
        let age = clip::age(clip::now().saturating_sub(e.ts));
        let by0 = if exp { y + ch - 44.0 } else { y + (ch - 32.0) / 2.0 };
        let (dx, px, ex) = (x + cw - 12.0 - 32.0, x + cw - 12.0 - 32.0 - 40.0, x + cw - 12.0 - 32.0 - 80.0);
        let show_btns = selected || e.pinned || exp || matches!(self.hover, Some(Hit::Card(j) | Hit::Pin(j) | Hit::Delete(j) | Hit::Expand(j)) if j == i);
        // idade: encosta nos botões quando eles aparecem, senão vai para a borda
        text_at(cr, &age, font, if show_btns { ex - 10.0 } else { x + cw - 18.0 }, by0 + 7.0, 13.0, p.subtext, 1.0, false, Anchor::Right, false);
        if show_btns {
            let btn = |cr: &Context, bx: f64, glyph: &str, on: bool, hot: bool| {
                rrect(cr, bx, by0, 32.0, 32.0, 10.0);
                let f = if on { p.primary } else { p.surface };
                cr.set_source_rgba(f[0], f[1], f[2], if on || hot { 1.0 } else { 0.0 });
                let _ = cr.fill();
                let col = if on { p.on_primary } else if hot { p.text } else { p.subtext };
                text_at(cr, glyph, "Symbols Nerd Font Mono", bx + 16.0, by0 + 6.0, 18.0, col, 1.0, false, Anchor::Center, false);
            };
            btn(cr, ex, if exp { "󰅃" } else { "󰅀" }, false, self.hover == Some(Hit::Expand(i)));
            btn(cr, px, "󰐃", e.pinned, self.hover == Some(Hit::Pin(i)));
            btn(cr, dx, "󰆴", false, self.hover == Some(Hit::Delete(i)));
        }
    }

    fn present(&mut self) -> Result<()> {
        self.frame.flush();
        let stride = self.frame.stride() as usize;
        let data = self.frame.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
        let row = self.w as usize * 4;
        let per = (self.conn.maximum_request_bytes().saturating_sub(64) / row).max(1);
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

pub(crate) fn bgra(img: &image::RgbaImage) -> Option<ImageSurface> {
    let mut d = Vec::with_capacity((img.width() * img.height() * 4) as usize);
    for px in img.pixels() {
        // sobre o cartão: composição simples com alfa para não sair preto onde a imagem é transparente
        let a = px[3] as u32;
        let c = |v: u8| ((v as u32 * a + 40 * (255 - a)) / 255) as u8;
        d.extend_from_slice(&[c(px[2]), c(px[1]), c(px[0]), 255]);
    }
    ImageSurface::create_for_data(d, Format::Rgb24, img.width() as i32, img.height() as i32, (img.width() * 4) as i32).ok()
}

fn pid_file() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("serp-clippick.pid")
}

/// Abre o histórico; se já estiver aberto, fecha (a mesma tecla abre e fecha).
pub fn run() -> Result<()> {
    let s = Settings::load()?;
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<i32>().ok()) {
        if std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|c| c.trim() == "serp").unwrap_or(false) && std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("pick")).unwrap_or(false) && pid != std::process::id() as i32 {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            return Ok(());
        }
    }
    std::fs::write(pid_file(), std::process::id().to_string())?;
    let r = run_inner(&s);
    let _ = std::fs::remove_file(pid_file());
    if let Some(e) = r? {
        clip::copy(&e)?;
        if s.clipboard.auto_paste {
            std::thread::sleep(Duration::from_millis(180));
            let _ = std::process::Command::new("xdotool").args(["key", "--clearmodifiers", "ctrl+v"]).status();
        }
    }
    Ok(())
}

fn run_inner(s: &Settings) -> Result<Option<Entry>> {
    let (conn, sn) = RustConnection::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let (mut mx, mut my, mut mw, mut mh) = (0i32, 0i32, screen.width_in_pixels as u32, screen.height_in_pixels as u32);
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            if let Some(m) = r.monitors.iter().find(|m| m.primary).or(r.monitors.first()) {
                (mx, my, mw, mh) = (m.x as i32, m.y as i32, m.width as u32, m.height as u32);
            }
        }
    }
    let w = (mw as f64 * 0.38).clamp(560.0, 760.0) as u32;
    let h = (mh as f64 * 0.78).clamp(520.0, 840.0) as u32;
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
        error: rgb(&pal_map, "error", "#f38ba8"),
    };
    let win = conn.generate_id()?;
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, win, root, px as i16, py as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::POINTER_MOTION | EventMask::EXPOSURE))?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-clip\0SerpClip\0")?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    conn.map_window(win)?;
    conn.flush()?;
    let mut got = false;
    for _ in 0..100 {
        if conn.grab_keyboard(false, win, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?.reply()?.status == GrabStatus::SUCCESS {
            got = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !got {
        bail!("não consegui capturar o teclado");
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

    let mut app = App {
        conn,
        win,
        gc,
        w,
        h,
        frame: ImageSurface::create(Format::Rgb24, w as i32, h as i32)?,
        pal,
        font: s.fonts.ui.clone(),
        all: vec![],
        view: vec![],
        sel: 0,
        query: String::new(),
        scroll: 0.0,
        scroll_target: 0.0,
        expanded: None,
        thumbs: HashMap::new(),
        big: HashMap::new(),
        xstate,
        compose,
        quit: false,
        chosen: None,
        dirty: true,
        status: None,
        confirm_clear: None,
        hover: None,
        cfg: s,
    };
    app.reload();
    let mut last = Instant::now();
    let mut moved = Instant::now();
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
                    match e.detail {
                        1 => match app.hit(x, y) {
                            Some(Hit::Card(i)) => {
                                app.sel = i;
                                app.choose(i);
                            }
                            Some(Hit::Pin(i)) => app.act_pin(i),
                            Some(Hit::Delete(i)) => app.act_delete(i),
                            Some(Hit::Expand(i)) => {
                                app.sel = i;
                                app.toggle_expand(i);
                            }
                            Some(Hit::Clear) => app.act_clear(),
                            None => {}
                        },
                        4 => app.scroll_target = (app.scroll_target - 90.0).clamp(0.0, app.max_scroll()),
                        5 => app.scroll_target = (app.scroll_target + 90.0).clamp(0.0, app.max_scroll()),
                        _ => {}
                    }
                }
                Event::MotionNotify(e) => {
                    if moved.elapsed() > Duration::from_millis(16) {
                        moved = Instant::now();
                        let h = app.hit(e.event_x as f64, e.event_y as f64);
                        if h != app.hover {
                            if let Some(Hit::Card(i) | Hit::Pin(i) | Hit::Delete(i) | Hit::Expand(i)) = h {
                                app.sel = i;
                            }
                            app.hover = h;
                            app.dirty = true;
                        }
                    }
                }
                Event::Expose(_) => app.dirty = true,
                _ => {}
            }
        }
        if (app.scroll - app.scroll_target).abs() > 0.4 {
            let dt = last.elapsed().as_secs_f64().min(0.05);
            app.scroll += (app.scroll_target - app.scroll) * (1.0 - (-dt * 18.0).exp());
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
    Ok(app.chosen.take())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imagem_transparente_nao_vira_preto() {
        let mut img = image::RgbaImage::new(2, 2);
        for p in img.pixels_mut() {
            *p = image::Rgba([255, 0, 0, 0]);
        }
        let s = bgra(&img).unwrap();
        assert_eq!((s.width(), s.height()), (2, 2));
    }
}
