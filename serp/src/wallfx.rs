// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Troca de wallpaper com dissolução (crossfade) direto no fundo (root) do X.
//!
//! As duas imagens são decodificadas e ajustadas a cada monitor ("preencher": cobre e corta no centro, como o `feh --bg-fill`)
//! em paralelo; depois cada quadro é uma mistura das duas, enviada como pixmap de fundo. O picom repinta a cada quadro, então
//! a janelas e a barra continuam por cima, normalmente. O último quadro fica como fundo permanente (como o feh faz).
use anyhow::{Context, Result};
use std::path::Path;
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// Imagem ajustada à área virtual inteira (BGRX, 4 bytes por pixel), com o corte de cada monitor.
fn render(path: &Path, mons: &[(i32, i32, u32, u32)], w: u32, h: u32) -> Option<Vec<u8>> {
    let img = image::open(path).ok()?.to_rgba8();
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for &(mx, my, mw, mh) in mons {
        let k = (mw as f64 / iw).max(mh as f64 / ih);
        let (nw, nh) = (((iw * k).round() as u32).max(mw), ((ih * k).round() as u32).max(mh));
        let scaled = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
        let (ox, oy) = ((nw - mw) / 2, (nh - mh) / 2);
        for y in 0..mh {
            let gy = my + y as i32;
            if gy < 0 || gy >= h as i32 {
                continue;
            }
            for x in 0..mw {
                let gx = mx + x as i32;
                if gx < 0 || gx >= w as i32 {
                    continue;
                }
                let p = scaled.get_pixel(ox + x, oy + y).0;
                let o = ((gy as u32 * w + gx as u32) * 4) as usize;
                buf[o] = p[2];
                buf[o + 1] = p[1];
                buf[o + 2] = p[0];
                buf[o + 3] = 255;
            }
        }
    }
    Some(buf)
}

/// out = a + (b - a) * t, com t em 0..=256.
fn blend(a: &[u8], b: &[u8], t: u32, out: &mut [u8]) {
    let it = 256 - t;
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        *o = ((x as u32 * it + y as u32 * t) >> 8) as u8;
    }
}

fn upload(conn: &RustConnection, pm: Pixmap, gc: Gcontext, w: u32, h: u32, depth: u8, data: &[u8]) -> Result<()> {
    let maxlen = conn.maximum_request_bytes().saturating_sub(64);
    let row = w as usize * 4;
    let per = (maxlen / row).max(1);
    let mut y = 0usize;
    while y < h as usize {
        let n = per.min(h as usize - y);
        conn.put_image(ImageFormat::Z_PIXMAP, pm, gc, w as u16, n as u16, 0, y as i16, 0, depth, &data[y * row..(y + n) * row])?;
        y += n;
    }
    Ok(())
}

/// Dissolve `old` em `new` em `ms` milissegundos. `tick(e)` é chamado a cada quadro com o progresso já suavizado (0..1),
/// para o chamador sincronizar outras coisas (cores, bordas). Se alguma imagem não puder ser lida, devolve Err e nada mudou.
pub fn crossfade(old: &Path, new: &Path, ms: u32, tick: &mut dyn FnMut(f64)) -> Result<()> {
    let (conn, sn) = RustConnection::connect(None).context("sem conexão com o X")?;
    let screen = conn.setup().roots[sn].clone();
    let root = screen.root;
    let (w, h, depth) = (screen.width_in_pixels as u32, screen.height_in_pixels as u32, screen.root_depth);
    let mut mons: Vec<(i32, i32, u32, u32)> = vec![];
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            mons = r.monitors.iter().map(|m| (m.x as i32, m.y as i32, m.width as u32, m.height as u32)).collect();
        }
    }
    if mons.is_empty() {
        mons.push((0, 0, w, h));
    }
    let (a, b) = std::thread::scope(|s| {
        let ta = s.spawn(|| render(old, &mons, w, h));
        let tb = s.spawn(|| render(new, &mons, w, h));
        (ta.join().ok().flatten(), tb.join().ok().flatten())
    });
    let (a, b) = (a.context("não consegui ler o wallpaper anterior")?, b.context("não consegui ler o novo wallpaper")?);

    let xroot = conn.intern_atom(false, b"_XROOTPMAP_ID")?.reply()?.atom;
    let eset = conn.intern_atom(false, b"ESETROOT_PMAP_ID")?.reply()?.atom;
    // pixmap de fundo que já existe (do feh ou da troca anterior): é descartado no fim, para não acumular
    let prev_root_pm = conn.get_property(false, root, xroot, AtomEnum::PIXMAP, 0, 1)?.reply().ok().and_then(|p| p.value32().and_then(|mut v| v.next())).filter(|&p| p != 0);

    let gc = conn.generate_id()?;
    let first = conn.generate_id()?;
    conn.create_pixmap(depth, first, root, w as u16, h as u16)?;
    conn.create_gc(gc, first, &CreateGCAux::new())?;
    conn.free_pixmap(first)?; // só queria o gc (todo pixmap tem a mesma profundidade)
    let mut frame = vec![0u8; a.len()];
    let curve = Some([0.4f32, 0.0, 0.2, 1.0]);
    let dur = Duration::from_millis(ms.max(50) as u64);
    let t0 = Instant::now();
    let mut last_pm: Option<Pixmap> = None;
    loop {
        let t = (t0.elapsed().as_secs_f64() / dur.as_secs_f64()).min(1.0);
        let e = crate::motion::eval(curve, t as f32) as f64;
        tick(e);
        let data: &[u8] = if t >= 1.0 {
            &b
        } else {
            blend(&a, &b, (e * 256.0).round().clamp(0.0, 256.0) as u32, &mut frame);
            &frame
        };
        let pm = conn.generate_id()?;
        conn.create_pixmap(depth, pm, root, w as u16, h as u16)?;
        upload(&conn, pm, gc, w, h, depth, data)?;
        conn.change_window_attributes(root, &ChangeWindowAttributesAux::new().background_pixmap(pm))?;
        conn.change_property32(PropMode::REPLACE, root, xroot, AtomEnum::PIXMAP, &[pm])?;
        conn.change_property32(PropMode::REPLACE, root, eset, AtomEnum::PIXMAP, &[pm])?;
        conn.clear_area(true, root, 0, 0, 0, 0)?;
        conn.flush()?;
        if let Some(p) = last_pm.replace(pm) {
            conn.free_pixmap(p)?;
        }
        if t >= 1.0 {
            break;
        }
        // ~60 quadros por segundo; se a mistura demorar mais, o tempo manda (os quadros são pulados, a duração não muda)
        std::thread::sleep(Duration::from_millis(8));
    }
    // o último quadro vira o fundo permanente e o pixmap antigo é descartado
    conn.set_close_down_mode(CloseDown::RETAIN_PERMANENT)?;
    if let Some(old_pm) = prev_root_pm {
        if Some(old_pm) != last_pm {
            let _ = conn.kill_client(old_pm);
        }
    }
    conn.get_input_focus()?.reply()?; // garante que tudo foi processado antes de fechar a conexão
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistura_nas_pontas_e_no_meio() {
        let a = [0u8, 100, 200, 255];
        let b = [255u8, 100, 0, 255];
        let mut o = [0u8; 4];
        blend(&a, &b, 0, &mut o);
        assert_eq!(o, a);
        blend(&a, &b, 128, &mut o);
        assert_eq!(o, [127, 100, 100, 255]);
        blend(&a, &b, 256, &mut o);
        assert_eq!(o[0], 255);
        assert_eq!(o[2], 0);
    }

    #[test]
    fn imagem_cobre_o_monitor_e_corta_no_centro() {
        let dir = std::env::temp_dir().join(format!("serp-wallfx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.png");
        // 4x2: metade esquerda vermelha, direita azul; monitor 2x2 (cobrir = cortar as pontas)
        let mut img = image::RgbaImage::new(4, 2);
        for (x, _, px) in img.enumerate_pixels_mut() {
            *px = if x < 2 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) };
        }
        img.save(&p).unwrap();
        let buf = render(&p, &[(0, 0, 2, 2)], 2, 2).unwrap();
        assert_eq!(buf.len(), 16);
        assert!(buf.chunks(4).all(|c| c[3] == 255));
        assert!(render(Path::new("/nao/existe.png"), &[(0, 0, 2, 2)], 2, 2).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
