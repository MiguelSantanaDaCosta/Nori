// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Política única de monitor para os painéis (central, e os próximos): `display.panel_monitor` = primary | pointer | focused,
//! sempre com fallback para o principal (e, sem RandR, a tela inteira). Também calcula o espaço que a barra reserva.
use crate::config::Settings;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

pub type Geo = (i32, i32, i32, i32); // x, y, largura, altura

/// Escolhe o retângulo (entre `mons`) pela política. Função pura: testada sem X.
pub fn choose(mons: &[(Geo, bool)], policy: &str, pointer: Option<(i32, i32)>, focus: Option<(i32, i32)>, screen: Geo) -> Geo {
    let inside = |g: &Geo, p: (i32, i32)| p.0 >= g.0 && p.0 < g.0 + g.2 && p.1 >= g.1 && p.1 < g.1 + g.3;
    let by = |pt: Option<(i32, i32)>| pt.and_then(|p| mons.iter().find(|m| inside(&m.0, p)).map(|m| m.0));
    let picked = match policy {
        "pointer" => by(pointer),
        "focused" => by(focus).or_else(|| by(pointer)),
        _ => None,
    };
    picked.or_else(|| mons.iter().find(|m| m.1).or(mons.first()).map(|m| m.0)).unwrap_or(screen)
}

pub fn pick(conn: &RustConnection, root: Window, screen_wh: (i32, i32), policy: &str) -> Geo {
    let mut mons: Vec<(Geo, bool)> = vec![];
    if let Ok(c) = conn.randr_get_monitors(root, true) {
        if let Ok(r) = c.reply() {
            for m in r.monitors {
                mons.push(((m.x as i32, m.y as i32, m.width as i32, m.height as i32), m.primary));
            }
        }
    }
    let pointer = conn.query_pointer(root).ok().and_then(|c| c.reply().ok()).map(|p| (p.root_x as i32, p.root_y as i32));
    // centro da janela em foco (em coordenadas da raiz)
    let focus = conn.get_input_focus().ok().and_then(|c| c.reply().ok()).map(|f| f.focus).filter(|w| *w > 1).and_then(|w| {
        let g = conn.get_geometry(w).ok()?.reply().ok()?;
        let t = conn.translate_coordinates(w, root, 0, 0).ok()?.reply().ok()?;
        Some((t.dst_x as i32 + g.width as i32 / 2, t.dst_y as i32 + g.height as i32 / 2))
    });
    choose(&mons, policy, pointer, focus, (0, 0, screen_wh.0, screen_wh.1))
}

/// Espaço reservado pela barra: (em cima, embaixo, à direita), em px. A barra do eww ocupa `width + margin` do lado em que fica.
pub fn bar_reserve(s: &Settings) -> (i32, i32, i32) {
    if !s.bar.enabled {
        return (0, 0, 0);
    }
    let r = (s.bar.width + s.bar.margin) as i32;
    match s.bar.position.as_str() {
        "top" => (r, 0, 0),
        "bottom" => (0, r, 0),
        "right" => (0, 0, r),
        _ => (0, 0, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Geo = (0, 0, 1920, 1080);
    const B: Geo = (1920, 0, 1366, 768);
    const NEG: Geo = (-1366, 0, 1366, 768);

    #[test]
    fn politicas_de_monitor_com_fallback() {
        let m = [(A, true), (B, false)];
        let scr = (0, 0, 3286, 1080);
        assert_eq!(choose(&m, "primary", Some((2000, 10)), None, scr), A);
        assert_eq!(choose(&m, "pointer", Some((2000, 10)), None, scr), B);
        assert_eq!(choose(&m, "pointer", None, None, scr), A, "sem ponteiro: principal");
        assert_eq!(choose(&m, "focused", Some((10, 10)), Some((2500, 300)), scr), B);
        assert_eq!(choose(&m, "focused", Some((2000, 10)), None, scr), B, "sem janela em foco: ponteiro");
        assert_eq!(choose(&m, "qualquer-coisa", Some((2000, 10)), None, scr), A, "política desconhecida: principal");
        assert_eq!(choose(&[], "pointer", None, None, scr), scr, "sem RandR: tela inteira");
        let n = [(A, true), (NEG, false)];
        assert_eq!(choose(&n, "pointer", Some((-100, 50)), None, scr), NEG, "origem negativa");
        assert_eq!(choose(&[(A, false), (B, false)], "primary", None, None, scr), A, "nenhum principal: o primeiro");
    }

    #[test]
    fn reserva_da_barra_por_posicao() {
        let mut s = Settings::default();
        s.bar.width = 48;
        s.bar.margin = 10;
        s.bar.position = "top".into();
        assert_eq!(bar_reserve(&s), (58, 0, 0));
        s.bar.position = "bottom".into();
        assert_eq!(bar_reserve(&s), (0, 58, 0));
        s.bar.position = "right".into();
        assert_eq!(bar_reserve(&s), (0, 0, 58));
        s.bar.position = "left".into();
        assert_eq!(bar_reserve(&s), (0, 0, 0));
        s.bar.enabled = false;
        s.bar.position = "top".into();
        assert_eq!(bar_reserve(&s), (0, 0, 0));
    }
}
