// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Alt+Tab com prévias das janelas (`serp switcher`): uma faixa de cartões com a miniatura de cada janela, na ordem de uso.
//!
//! O atalho (sxhkd: `alt + Tab`) roda este programa com o Alt ainda apertado. Ele captura o teclado e: Tab/Shift+Tab/setas
//! percorrem, soltar o Alt (ou Enter) troca para a janela escolhida, Esc cancela. Um toque rápido (Alt solto antes de a janela
//! abrir) só alterna para a janela anterior, sem mostrar nada. As miniaturas vêm do conteúdo real da janela (visível no
//! workspace atual); as de outros workspaces mostram o ícone da classe e o número do workspace.
use crate::lockui::{Anchor, Rgb, kb_names, layout, rrect, text_at};
use crate::{config::Settings, palette};
use anyhow::{Context as _, Result, bail};
use cairo::{Context, Format, ImageSurface};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use xkbcommon::xkb;

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub id: u32,
    pub class: String,
    pub desk: String,
    pub visible: bool,
    pub hidden: bool,
}

/// Janelas de todos os workspaces, da mais recente para a mais antiga (usa o `focusHistory` do bspwm).
pub fn parse_windows(state: &serde_json::Value) -> Vec<Win> {
    fn walk(n: &serde_json::Value, desk: &str, desk_visible: bool, out: &mut Vec<Win>) {
        if n.is_null() {
            return;
        }
        if let Some(c) = n.get("client").filter(|c| !c.is_null()) {
            let hidden = n["hidden"].as_bool().unwrap_or(false);
            out.push(Win { id: n["id"].as_u64().unwrap_or(0) as u32, class: c["className"].as_str().unwrap_or("?").to_string(), desk: desk.to_string(), visible: desk_visible && !hidden, hidden });
        }
        walk(&n["firstChild"], desk, desk_visible, out);
        walk(&n["secondChild"], desk, desk_visible, out);
    }
    let mut all = vec![];
    for m in state["monitors"].as_array().cloned().unwrap_or_default() {
        let fd = m["focusedDesktopId"].as_u64();
        for d in m["desktops"].as_array().cloned().unwrap_or_default() {
            walk(&d["root"], d["name"].as_str().unwrap_or("?"), d["id"].as_u64() == fd, &mut all);
        }
    }
    let mut order: Vec<u32> = vec![];
    // o bspwm guarda do mais antigo para o mais novo (a janela atual é a última)
    for h in state["focusHistory"].as_array().cloned().unwrap_or_default().into_iter().rev() {
        if let Some(n) = h["nodeId"].as_u64().map(|n| n as u32).filter(|&n| n != 0) {
            if !order.contains(&n) {
                order.push(n);
            }
        }
    }
    all.sort_by_key(|w| order.iter().position(|&o| o == w.id).unwrap_or(usize::MAX));
    all
}

fn bspc(args: &[&str]) -> String {
    std::process::Command::new("bspc").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

pub fn focus(id: u32) {
    let n = format!("0x{id:08X}");
    let desk = bspc(&["query", "-D", "-n", &n]);
    if !desk.is_empty() {
        bspc(&["desktop", "-f", &desk]);
    }
    bspc(&["node", &n, "-g", "hidden=off"]);
    bspc(&["node", &n, "-f"]);
}

fn rgb(m: &palette::Palette, k: &str, d: &str) -> Rgb {
    let c = crate::lockui::mascot::hex(m.get(k).map(String::as_str).unwrap_or(d));
    [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0]
}

fn window_title(conn: &RustConnection, w: u32) -> String {
    let net = conn.intern_atom(false, b"_NET_WM_NAME").ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
    if let Some(a) = net {
        if let Some(r) = conn.get_property(false, w, a, AtomEnum::ANY, 0, 64).ok().and_then(|c| c.reply().ok()) {
            if !r.value.is_empty() {
                return String::from_utf8_lossy(&r.value).into_owned();
            }
        }
    }
    conn.get_property(false, w, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 64).ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default()
}

/// Conteúdo atual da janela como superfície do cairo (None se não der para capturar).
pub(crate) fn snapshot(conn: &RustConnection, w: u32) -> Option<ImageSurface> {
    let g = conn.get_geometry(w).ok()?.reply().ok()?;
    if g.width < 8 || g.height < 8 {
        return None;
    }
    let img = conn.get_image(ImageFormat::Z_PIXMAP, w, 0, 0, g.width, g.height, u32::MAX).ok()?.reply().ok()?;
    if img.depth != 24 && img.depth != 32 {
        return None;
    }
    let mut d = img.data;
    // pixels vêm como BGRX; o cairo Rgb24 ignora o byte alto, mas garantimos opaco
    for px in d.chunks_exact_mut(4) {
        px[3] = 255;
    }
    ImageSurface::create_for_data(d, Format::Rgb24, g.width as i32, g.height as i32, g.width as i32 * 4).ok()
}

struct Card {
    win: Win,
    title: String,
    shot: Option<ImageSurface>,
}

fn draw(frame: &ImageSurface, w: f64, h: f64, cards: &[Card], sel: usize, scroll: f64, card_w: f64, p: &Pal, font: &str) {
    let cr = Context::new(frame).unwrap();
    cr.set_source_rgb(p.bg[0], p.bg[1], p.bg[2]);
    let _ = cr.paint();
    let (pad, gap) = (22.0, 14.0);
    let (thumb_h, card_h) = (card_w * 0.62, card_w * 0.62 + 64.0);
    for (i, c) in cards.iter().enumerate() {
        let x = pad + i as f64 * (card_w + gap) - scroll;
        if x + card_w < 0.0 || x > w {
            continue;
        }
        let y = pad + 6.0;
        rrect(&cr, x, y, card_w, card_h, 18.0);
        let bg = if i == sel { p.surface_hi } else { p.surface };
        cr.set_source_rgb(bg[0], bg[1], bg[2]);
        let _ = cr.fill_preserve();
        if i == sel {
            cr.set_source_rgb(p.primary[0], p.primary[1], p.primary[2]);
            cr.set_line_width(3.0);
            let _ = cr.stroke();
        } else {
            cr.new_path();
        }
        let (tx, ty, tw) = (x + 10.0, y + 10.0, card_w - 20.0);
        cr.save().ok();
        rrect(&cr, tx, ty, tw, thumb_h - 10.0, 12.0);
        cr.clip();
        cr.set_source_rgb(p.bg[0], p.bg[1], p.bg[2]);
        let _ = cr.paint();
        if let Some(s) = &c.shot {
            let (sw, sh) = (s.width() as f64, s.height() as f64);
            let k = (tw / sw).min((thumb_h - 10.0) / sh);
            cr.translate(tx + (tw - sw * k) / 2.0, ty + (thumb_h - 10.0 - sh * k) / 2.0);
            cr.scale(k, k);
            let _ = cr.set_source_surface(s, 0.0, 0.0);
            cr.source().set_filter(cairo::Filter::Good);
            let _ = cr.paint();
        }
        cr.restore().ok();
        if c.shot.is_none() {
            let ini: String = c.win.class.chars().find(|ch| ch.is_alphanumeric()).map(|ch| ch.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
            text_at(&cr, &ini, font, x + card_w / 2.0, ty + (thumb_h - 10.0) / 2.0 - 28.0, 56.0, p.primary, 0.9, true, Anchor::Center, false);
        }
        // selo do workspace (e "oculta")
        let tag = if c.win.hidden { format!("{} · oculta", c.win.desk) } else { c.win.desk.clone() };
        let tw2 = layout(&cr, &tag, font, 12.0, true).pixel_size().0 as f64 + 16.0;
        rrect(&cr, tx + 6.0, ty + 6.0, tw2, 22.0, 8.0);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
        let _ = cr.fill();
        text_at(&cr, &tag, font, tx + 14.0, ty + 9.0, 12.0, [1.0, 1.0, 1.0], 1.0, true, Anchor::Left, false);
        // classe e título
        let l = layout(&cr, &c.title, font, 14.0, false);
        l.set_width(((card_w - 24.0) * pango::SCALE as f64) as i32);
        l.set_ellipsize(pango::EllipsizeMode::End);
        l.set_alignment(pango::Alignment::Center);
        let col = if i == sel { p.text } else { p.subtext };
        cr.set_source_rgb(col[0], col[1], col[2]);
        cr.move_to(x + 12.0, y + thumb_h + 6.0);
        pangocairo::functions::show_layout(&cr, &l);
        text_at(&cr, &c.win.class, font, x + card_w / 2.0, y + thumb_h + 30.0, 12.0, p.outline, 1.0, false, Anchor::Center, false);
    }
    let _ = h;
}

struct Pal {
    bg: Rgb,
    surface: Rgb,
    surface_hi: Rgb,
    text: Rgb,
    subtext: Rgb,
    primary: Rgb,
    outline: Rgb,
}

pub fn run(reverse: bool) -> Result<()> {
    let state: serde_json::Value = serde_json::from_str(&bspc(&["wm", "-d"])).context("não consegui ler o estado do bspwm")?;
    let wins: Vec<Win> = parse_windows(&state).into_iter().filter(|w| w.class != "Eww").collect();
    if wins.len() < 2 {
        return Ok(()); // nada para alternar
    }
    let (conn, sn) = RustConnection::connect(None).context("sem conexão com o X")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let n = wins.len();
    let mut sel = if reverse { n - 1 } else { 1 };

    // grab: só depois dele sabemos se o Alt ainda está apertado
    let cur = conn.generate_id()?;
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, cur, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().override_redirect(1))?;
    conn.map_window(cur)?;
    let mut got = false;
    for _ in 0..100 {
        if conn.grab_keyboard(false, cur, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?.reply()?.status == GrabStatus::SUCCESS {
            got = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if !got {
        bail!("não consegui capturar o teclado");
    }
    let alt_down = |conn: &RustConnection| -> bool {
        // keycodes do Alt (L=64, R=108 no layout padrão); confirma também pelo mapa de modificadores
        conn.query_keymap().ok().and_then(|c| c.reply().ok()).map(|k| [64usize, 108].iter().any(|&c| k.keys[c / 8] & (1 << (c % 8)) != 0)).unwrap_or(true)
    };
    if !alt_down(&conn) {
        // toque rápido: troca para a anterior sem mostrar nada
        conn.ungrab_keyboard(x11rb::CURRENT_TIME)?;
        conn.flush()?;
        focus(wins[sel].id);
        return Ok(());
    }

    // monitor onde está o ponteiro
    let ptr = conn.query_pointer(root)?.reply()?;
    let (mut mx, mut my, mut mw, mut mh) = (0i32, 0i32, screen.width_in_pixels as u32, screen.height_in_pixels as u32);
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            if let Some(m) = r.monitors.iter().find(|m| (ptr.root_x as i32) >= m.x as i32 && (ptr.root_x as i32) < m.x as i32 + m.width as i32 && (ptr.root_y as i32) >= m.y as i32 && (ptr.root_y as i32) < m.y as i32 + m.height as i32).or(r.monitors.first()) {
                (mx, my, mw, mh) = (m.x as i32, m.y as i32, m.width as u32, m.height as u32);
            }
        }
    }
    let s = Settings::load()?;
    let (pm, _) = palette::resolve(&s)?;
    let pal = Pal { bg: rgb(&pm, "bg", "#181825"), surface: rgb(&pm, "surface", "#313244"), surface_hi: rgb(&pm, "surface_hi", "#45475a"), text: rgb(&pm, "text", "#cdd6f4"), subtext: rgb(&pm, "subtext", "#a6adc8"), primary: rgb(&pm, "primary", "#cba6f7"), outline: rgb(&pm, "outline", "#6c7086") };

    // miniaturas e títulos (antes de abrir a janela do próprio seletor, para ela não aparecer nas capturas)
    let cards: Vec<Card> = wins.iter().map(|w| Card { title: window_title(&conn, w.id), shot: if w.visible { snapshot(&conn, w.id) } else { crate::overview::load_thumb(w.id) }, win: w.clone() }).collect();

    let max_w = mw as f64 - 60.0;
    let (pad, gap) = (22.0, 14.0);
    let card_w = ((max_w - 2.0 * pad + gap) / n as f64 - gap).clamp(150.0, 280.0);
    let content = 2.0 * pad + n as f64 * (card_w + gap) - gap;
    let w = content.min(max_w).max(300.0) as u32;
    let h = (card_w * 0.62 + 64.0 + 2.0 * pad + 12.0) as u32;
    let (px, py) = (mx + ((mw - w) / 2) as i32, my + ((mh - h) / 2) as i32);
    let win = conn.generate_id()?;
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, win, root, px as i16, py as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().override_redirect(1).background_pixel(screen.black_pixel).event_mask(EventMask::EXPOSURE | EventMask::BUTTON_PRESS))?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"serp-switcher\0SerpSwitcher\0")?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    conn.map_window(win)?;
    conn.flush()?;
    let _ = conn.grab_pointer(true, win, EventMask::BUTTON_PRESS, GrabMode::ASYNC, GrabMode::ASYNC, x11rb::NONE, x11rb::NONE, x11rb::CURRENT_TIME)?.reply();

    let ctx = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let kn = kb_names();
    let keymap = xkb::Keymap::new_from_names(&ctx, &kn.rules, &kn.model, &kn.layout, &kn.variant, if kn.options.is_empty() { None } else { Some(kn.options.clone()) }, xkb::KEYMAP_COMPILE_NO_FLAGS)
        .or_else(|| xkb::Keymap::new_from_names(&ctx, "", "", "us", "", None, xkb::KEYMAP_COMPILE_NO_FLAGS))
        .context("mapa de teclas")?;
    let mut xstate = xkb::State::new(&keymap);
    let mut frame = ImageSurface::create(Format::Rgb24, w as i32, h as i32)?;
    let mut scroll = 0.0f64;
    let mut dirty = true;
    let mut commit = false;
    let mut cancel = false;
    let started = Instant::now();
    use xkbcommon::xkb::keysyms as k;
    loop {
        while let Some(ev) = conn.poll_for_event()? {
            match ev {
                Event::KeyPress(e) => {
                    let code = xkb::Keycode::new(e.detail as u32);
                    let sym = xstate.key_get_one_sym(code).raw();
                    let shift = xstate.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE);
                    match sym {
                        k::KEY_Tab | k::KEY_Right | k::KEY_Down if !(sym == k::KEY_Tab && shift) => sel = (sel + 1) % n,
                        k::KEY_Tab | k::KEY_ISO_Left_Tab | k::KEY_Left | k::KEY_Up => sel = (sel + n - 1) % n,
                        k::KEY_Return | k::KEY_KP_Enter => commit = true,
                        k::KEY_Escape => cancel = true,
                        _ => {}
                    }
                    xstate.update_key(code, xkb::KeyDirection::Down);
                    dirty = true;
                }
                Event::KeyRelease(e) => {
                    let code = xkb::Keycode::new(e.detail as u32);
                    let sym = xstate.key_get_one_sym(code).raw();
                    xstate.update_key(code, xkb::KeyDirection::Up);
                    if matches!(sym, k::KEY_Alt_L | k::KEY_Alt_R | k::KEY_Meta_L | k::KEY_Meta_R) {
                        commit = true;
                    }
                }
                Event::ButtonPress(e) => {
                    let (x, y) = (e.event_x as f64, e.event_y as f64);
                    if x < 0.0 || y < 0.0 || x > w as f64 || y > h as f64 {
                        cancel = true;
                    } else {
                        let i = ((x - pad + scroll) / (card_w + gap)).floor();
                        if i >= 0.0 && (i as usize) < n {
                            sel = i as usize;
                            commit = true;
                        }
                    }
                }
                Event::Expose(_) => dirty = true,
                _ => {}
            }
        }
        // mantém o cartão escolhido à vista (quando há mais cartões do que cabem)
        let want = (pad + sel as f64 * (card_w + gap) + card_w / 2.0 - w as f64 / 2.0).clamp(0.0, (content - w as f64).max(0.0));
        if (scroll - want).abs() > 0.5 {
            scroll += (want - scroll) * 0.35;
            dirty = true;
        }
        if commit || cancel {
            break;
        }
        if dirty {
            draw(&frame, w as f64, h as f64, &cards, sel, scroll, card_w, &pal, &s.fonts.ui);
            frame.flush();
            let stride = frame.stride() as usize;
            let data = frame.data().map_err(|e| anyhow::anyhow!("cairo: {e}"))?;
            let row = w as usize * 4;
            let per = (conn.maximum_request_bytes().saturating_sub(64) / row).max(1);
            let mut y = 0usize;
            while y < h as usize {
                let nrows = per.min(h as usize - y);
                let mut buf = Vec::with_capacity(nrows * row);
                for i in 0..nrows {
                    buf.extend_from_slice(&data[(y + i) * stride..(y + i) * stride + row]);
                }
                conn.put_image(ImageFormat::Z_PIXMAP, win, gc, w as u16, nrows as u16, 0, y as i16, 0, screen.root_depth, &buf)?;
                y += nrows;
            }
            drop(data);
            conn.flush()?;
            dirty = false;
        }
        // segurança: se o Alt já foi solto e nenhum evento chegou (por exemplo, o grab perdeu o release), não fica preso
        if started.elapsed() > Duration::from_millis(400) && !alt_down(&conn) {
            commit = true;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    let _ = conn.ungrab_keyboard(x11rb::CURRENT_TIME);
    let _ = conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let _ = conn.destroy_window(win);
    let _ = conn.destroy_window(cur);
    let _ = conn.flush();
    if std::env::var_os("SERP_SWITCHER_DEBUG").is_some() {
        eprintln!("janelas={:?} escolhida={sel} commit={commit} cancel={cancel}", wins.iter().map(|w| format!("{:#x}:{}", w.id, w.class)).collect::<Vec<_>>());
    }
    if commit && !cancel {
        focus(wins[sel].id);
    }
    let _ = &mut frame;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estado() -> serde_json::Value {
        serde_json::json!({
            "focusHistory": [
                {"monitorId": 1, "desktopId": 10, "nodeId": 10},
                {"monitorId": 1, "desktopId": 11, "nodeId": 30},
                {"monitorId": 1, "desktopId": 10, "nodeId": 20},
                {"monitorId": 1, "desktopId": 12, "nodeId": 0},
                {"monitorId": 1, "desktopId": 11, "nodeId": 30}
            ],
            "monitors": [{
                "focusedDesktopId": 10,
                "desktops": [
                    {"id": 10, "name": "1", "root": {"id": 5, "client": null, "hidden": false,
                        "firstChild": {"id": 10, "client": {"className": "kitty"}, "hidden": false, "firstChild": null, "secondChild": null},
                        "secondChild": {"id": 20, "client": {"className": "Brave"}, "hidden": false, "firstChild": null, "secondChild": null}}},
                    {"id": 11, "name": "2", "root": {"id": 30, "client": {"className": "Code"}, "hidden": true, "firstChild": null, "secondChild": null}},
                    {"id": 12, "name": "3", "root": null}
                ]
            }]
        })
    }

    #[test]
    fn lista_as_janelas_na_ordem_de_uso() {
        let w = parse_windows(&estado());
        let ids: Vec<u32> = w.iter().map(|x| x.id).collect();
        assert_eq!(ids, [30, 20, 10], "mais recente primeiro, sem repetir");
        assert_eq!(w[0].class, "Code");
        assert!(w[0].hidden && !w[0].visible, "no outro workspace e oculta");
        assert!(w[1].visible && w[1].desk == "1");
    }

    #[test]
    fn workspace_vazio_e_historia_vazia_nao_quebram() {
        assert!(parse_windows(&serde_json::json!({})).is_empty());
        let w = parse_windows(&serde_json::json!({"monitors": [{"desktops": [{"id": 1, "name": "1", "root": {"id": 7, "client": {"className": "x"}, "hidden": false}}]}]}));
        assert_eq!(w.len(), 1);
    }
}
