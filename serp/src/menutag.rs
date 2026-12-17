// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! `serp menu-tag`: marca menus de contexto com a borda mais próxima do cursor (`_PICOM_ROLL` = "d" ou "u"), para o
//! picom v13 escolher se o menu se desenrola para baixo ou para cima (ver `motion::menu_roll_rule`).
//!
//! Por que um processo à parte: nas regras do picom não há posição do cursor nem comparação, e os scripts de animação
//! só têm + - * /. Só quem tem acesso ao X sabe se o menu abriu ABAIXO do cursor ou se o toolkit o virou para CIMA.
//! É o mesmo truque do `_PICOM_SLIDE`: um processo calcula e entrega a resposta como propriedade da janela.
//!
//! Corrida contra o picom: ele reage ao mesmo MapNotify para iniciar a animação. Os pedidos do cliente (tipo e
//! geometria) já foram processados quando o MapNotify chega, então a leitura nunca é velha; ganhar é questão de ser
//! rápido (3 idas ao servidor). Se perder, a janela fica sem marca e o picom usa "para baixo", sem ficar sem animação.
use anyhow::{Context, Result};
use std::path::PathBuf;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask, PropMode, Window};
use x11rb::wrapper::ConnectionExt as _;

/// Menu abriu para baixo do clique ("d") ou para cima ("u")? Compara o cursor com as bordas de cima e de baixo.
pub fn roll_direction(pointer_y: i32, top: i32, height: i32) -> &'static str {
    let (dt, db) = ((pointer_y - top).abs(), (pointer_y - (top + height)).abs());
    if dt <= db { "d" } else { "u" }
}

fn pid_file() -> PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/tmp".into());
    PathBuf::from(dir).join(format!("serp-menutag{}.pid", std::env::var("DISPLAY").unwrap_or_default().replace([':', '.', '/'], "_")))
}

pub fn running() -> bool {
    let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<u32>().ok()) else { return false };
    std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("menu-tag")).unwrap_or(false)
}

pub fn start() {
    if running() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new("setsid").arg("-f").arg(exe).arg("menu-tag").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    }
}

pub fn stop() {
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<u32>().ok()) {
        if running() {
            let _ = std::process::Command::new("kill").arg(pid.to_string()).status();
        }
    }
    let _ = std::fs::remove_file(pid_file());
}

pub fn daemon() -> Result<()> {
    if running() {
        anyhow::bail!("já está rodando");
    }
    let (conn, screen) = x11rb::connect(None).context("não consegui conectar ao X (DISPLAY?)")?;
    let root = conn.setup().roots[screen].root;
    let atom = |n: &str| -> Result<u32> { Ok(conn.intern_atom(false, n.as_bytes())?.reply()?.atom) };
    let (wtype, popup, dropdown, roll) = (atom("_NET_WM_WINDOW_TYPE")?, atom("_NET_WM_WINDOW_TYPE_POPUP_MENU")?, atom("_NET_WM_WINDOW_TYPE_DROPDOWN_MENU")?, atom("_PICOM_ROLL")?);
    conn.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY))?;
    conn.flush()?;
    let _ = std::fs::write(pid_file(), std::process::id().to_string());

    let is_menu = |w: Window| -> bool {
        conn.get_property(false, w, wtype, AtomEnum::ATOM, 0, 16).ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(|v| v.collect::<Vec<u32>>())).is_some_and(|v| v.contains(&popup) || v.contains(&dropdown))
    };
    // uma janela pode sumir entre o MapNotify e os pedidos: qualquer erro só descarta esta janela
    let tag = |w: Window| -> Option<()> {
        let g = conn.get_geometry(w).ok()?.reply().ok()?;
        let t = conn.translate_coordinates(w, root, 0, 0).ok()?.reply().ok()?;
        let p = conn.query_pointer(root).ok()?.reply().ok()?;
        let dir = roll_direction(p.root_y as i32, t.dst_y as i32, g.height as i32);
        conn.change_property8(PropMode::REPLACE, w, roll, AtomEnum::STRING, dir.as_bytes()).ok()?;
        conn.flush().ok()
    };
    loop {
        if let Event::MapNotify(e) = conn.wait_for_event().context("conexão com o X encerrada")? {
            if is_menu(e.window) {
                let _ = tag(e.window);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcao_do_rolo() {
        // menu de 200 px de altura em y=300; cursor perto do topo → abriu para baixo
        assert_eq!(roll_direction(305, 300, 200), "d");
        // cursor perto da borda de baixo (o toolkit virou o menu para cima)
        assert_eq!(roll_direction(495, 300, 200), "u");
        // empate vai para "d" (o padrão)
        assert_eq!(roll_direction(400, 300, 200), "d");
    }
}
