// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! A barra some quando há uma janela em tela cheia no monitor dela.
//!
//! A barra do eww é uma janela `dock` com reserva de espaço (struts); desmapeá-la faria as janelas mudarem de layout. Então, em
//! vez disso, ela vai para o FUNDO da pilha de janelas enquanto o monitor tem tela cheia no desktop em foco, e volta ao topo
//! quando a tela cheia acaba. O daemon escuta os eventos do bspwm (`bspc subscribe`) e confere de novo a cada poucos segundos
//! (a barra pode ser reaberta pelo `serp apply`).
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

fn bspc(args: &[&str]) -> String {
    Command::new("bspc").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Monitores (id -> retângulo x, y, w, h).
fn monitors() -> Vec<(String, (i32, i32, i32, i32))> {
    bspc(&["query", "-M"])
        .lines()
        .filter_map(|m| {
            let j: serde_json::Value = serde_json::from_str(&bspc(&["query", "-T", "-m", m])).ok()?;
            let r = &j["rectangle"];
            Some((m.to_string(), (r["x"].as_i64()? as i32, r["y"].as_i64()? as i32, r["width"].as_i64()? as i32, r["height"].as_i64()? as i32)))
        })
        .collect()
}

/// Monitores em que o desktop em foco tem uma janela em tela cheia.
pub fn fullscreen_monitors() -> HashSet<String> {
    let mut out = HashSet::new();
    for win in bspc(&["query", "-N", "-n", ".fullscreen"]).lines() {
        let (mon, desk) = (bspc(&["query", "-M", "-n", win]), bspc(&["query", "-D", "-n", win]));
        if mon.is_empty() || desk.is_empty() {
            continue;
        }
        if bspc(&["query", "-D", "-m", &mon, "-d", "focused"]) == desk {
            out.insert(mon);
        }
    }
    out
}

fn name_of(conn: &RustConnection, w: Window) -> String {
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

/// Janelas da barra (nome "Eww - topbar…") com a posição de cada uma.
fn bars(conn: &RustConnection, root: Window) -> Vec<(Window, i32, i32)> {
    let Some(tree) = conn.query_tree(root).ok().and_then(|c| c.reply().ok()) else { return vec![] };
    tree.children
        .into_iter()
        .filter(|&w| name_of(conn, w).starts_with("Eww - topbar"))
        .filter_map(|w| {
            let g = conn.get_geometry(w).ok()?.reply().ok()?;
            Some((w, g.x as i32 + g.width as i32 / 2, g.y as i32 + g.height as i32 / 2))
        })
        .collect()
}

/// Uma passada: baixa/levanta cada barra conforme o monitor dela tenha tela cheia. `lowered` lembra o que já foi feito.
fn sync(conn: &RustConnection, root: Window, lowered: &mut HashMap<Window, bool>) -> Result<()> {
    let fs = fullscreen_monitors();
    let mons = monitors();
    let bars = bars(conn, root);
    lowered.retain(|w, _| bars.iter().any(|b| b.0 == *w));
    for (w, cx, cy) in bars {
        let hide = mons.iter().find(|(_, (x, y, mw, mh))| cx >= *x && cx < x + mw && cy >= *y && cy < y + mh).map(|(id, _)| fs.contains(id)).unwrap_or(false);
        if lowered.get(&w).copied().unwrap_or(false) != hide {
            conn.configure_window(w, &ConfigureWindowAux::new().stack_mode(if hide { StackMode::BELOW } else { StackMode::ABOVE }))?;
            lowered.insert(w, hide);
            if std::env::var_os("SERP_BARFS_DEBUG").is_some() {
                eprintln!("barra {w:#x}: {}", if hide { "para o fundo (tela cheia)" } else { "volta ao topo" });
            }
        }
    }
    conn.flush()?;
    Ok(())
}

pub fn running() -> bool {
    Command::new("pgrep").args(["-u", &crate::paths::uid(), "-f", "serp barfs"]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

pub fn start() {
    if running() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new("setsid").arg("-f").arg(exe).arg("barfs").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

pub fn stop() {
    let _ = Command::new("pkill").args(["-u", &crate::paths::uid(), "-f", "serp barfs"]).status();
}

/// Daemon: roda até o bspwm encerrar.
/// Uma instância só: o `bspwmrc` roda `serp barfs &` a cada reinício do bspwm, e as antigas continuavam vivas (≈14 MB cada).
/// A trava (`flock`) some sozinha quando o processo morre, mesmo que seja morto à força. Devolve o arquivo, que deve ficar aberto.
fn single_instance() -> Option<std::fs::File> {
    use std::os::unix::io::AsRawFd;
    let _ = std::fs::create_dir_all(crate::paths::state_dir());
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(crate::paths::state_dir().join("barfs.lock")).ok()?;
    (unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(f)
}

pub fn run() -> Result<()> {
    let Some(_lock) = single_instance() else { return Ok(()) };
    let (conn, sn) = RustConnection::connect(None).context("sem conexão com o X")?;
    let root = conn.setup().roots[sn].root;
    let mut child = Command::new("bspc").args(["subscribe", "node_state", "node_focus", "node_add", "node_remove", "node_transfer", "desktop_focus", "monitor_focus", "monitor_geometry"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("bspc subscribe")?;
    let out = child.stdout.take().context("sem saída do bspc")?;
    let (tx, rx) = channel::<()>();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines() {
            if l.is_err() || tx.send(()).is_err() {
                break;
            }
        }
    });
    let mut lowered: HashMap<Window, bool> = HashMap::new();
    sync(&conn, root, &mut lowered)?;
    loop {
        match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(()) => {
                // junta rajadas de eventos (fullscreen dispara vários)
                std::thread::sleep(Duration::from_millis(25));
                while rx.try_recv().is_ok() {}
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break, // o bspwm saiu
        }
        sync(&conn, root, &mut lowered)?;
    }
    let _ = child.kill();
    Ok(())
}
