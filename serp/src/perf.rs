// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Perfis de desempenho/estilo (Super+Ctrl+P): estiloso, rápido, bateria e apresentação (mais "auto").
//!
//! O perfil NÃO mexe no seu `settings.toml`: ele é uma camada aplicada por cima das configurações só na hora de gerar os arquivos
//! (`overlay`), então voltar ao "estiloso" devolve tudo exatamente como você deixou. Além disso há efeitos fora dos arquivos:
//! taxa de atualização do painel, perfil de energia, não perturbe/caffeine e o wallpaper em vídeo.
use crate::{config::Settings, paths};
use anyhow::{Result, bail};
use std::process::{Command, Stdio};

pub const MODES: &[&str] = &["auto", "estiloso", "rapido", "bateria", "apresentacao"];
const REAL: &[&str] = &["estiloso", "rapido", "bateria", "apresentacao"];

pub fn label(m: &str) -> &'static str {
    match m {
        "auto" => "Automático",
        "estiloso" => "Estiloso",
        "rapido" => "Rápido",
        "bateria" => "Bateria",
        "apresentacao" => "Apresentação",
        _ => "?",
    }
}

pub fn describe(m: &str) -> &'static str {
    match m {
        "auto" => "Bateria quando desconectado, o escolhido em \"na bateria\" · senão Estiloso",
        "estiloso" => "Tudo como você configurou (blur, animações, wallpaper em vídeo)",
        "rapido" => "Sem blur e animações curtas: resposta imediata",
        "bateria" => "Sem blur/sombras/animações, vídeo parado, 48 Hz e perfil de energia econômico",
        "apresentacao" => "Sem animações, notificações pausadas, tela sempre ligada, vídeo parado",
        _ => "",
    }
}

pub fn on_battery() -> bool {
    crate::battery::read().map(|(_, dis)| dis).unwrap_or(false)
}

/// O perfil que vale agora (resolve o "auto").
pub fn effective_name(s: &Settings, on_battery: bool) -> String {
    let m = s.perf.mode.as_str();
    if m == "auto" || !REAL.contains(&m) {
        if on_battery && REAL.contains(&s.perf.on_battery.as_str()) { s.perf.on_battery.clone() } else { "estiloso".into() }
    } else {
        m.to_string()
    }
}

pub fn effective(s: &Settings) -> String {
    effective_name(s, on_battery())
}

/// O wallpaper em vídeo fica parado (só o quadro) neste perfil?
pub fn still_video(mode: &str) -> bool {
    matches!(mode, "bateria" | "apresentacao")
}

/// Camada do perfil sobre as configurações (função pura, testada).
pub fn overlay(s: &mut Settings, mode: &str) {
    let cap = |v: &mut u32, max: u32| *v = (*v).min(max);
    match mode {
        "rapido" => {
            s.appearance.blur = false;
            cap(&mut s.motion.open_ms, 160);
            cap(&mut s.motion.close_ms, 120);
            cap(&mut s.motion.geometry_ms, 140);
            cap(&mut s.motion.focus_ms, 100);
            cap(&mut s.motion.workspace_ms, 160);
            cap(&mut s.motion.popup_ms, 120);
            cap(&mut s.motion.fullscreen_ms, 300);
            cap(&mut s.bar.ws_anim_ms, 80);
            cap(&mut s.lock.fade_ms, 300);
        }
        "bateria" => {
            s.appearance.blur = false;
            s.appearance.shadows = false;
            s.appearance.animations = false;
            s.bar.ws_anim_ms = 0;
            s.lock.fade = false;
        }
        "apresentacao" => {
            s.appearance.animations = false;
            s.bar.ws_anim_ms = 0;
            s.lock.fade = false;
        }
        _ => {}
    }
}

/// Configurações com o perfil atual por cima: o que os geradores de arquivo devem usar.
pub fn effective_settings(s: &Settings) -> Settings {
    let mode = effective(s);
    let mut e = s.clone();
    overlay(&mut e, &mode);
    e
}

// ───────────────────────── estado e efeitos ─────────────────────────
fn st(name: &str) -> std::path::PathBuf {
    paths::state_dir().join(name)
}

fn read_state(name: &str) -> String {
    std::fs::read_to_string(st(name)).unwrap_or_default().trim().to_string()
}

fn write_state(name: &str, v: &str) {
    let _ = std::fs::create_dir_all(paths::state_dir());
    let _ = std::fs::write(st(name), v);
}

fn sh(prog: &str, args: &[&str]) -> String {
    Command::new(prog).args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Painel interno (eDP/LVDS) e as taxas que ele oferece: (saída, taxa atual, maior taxa).
pub fn parse_panel_rates(xrandr: &str) -> Option<(String, f64, f64)> {
    let mut lines = xrandr.lines();
    let head = lines.find(|l| (l.starts_with("eDP") || l.starts_with("LVDS")) && l.contains(" connected"))?;
    let out = head.split_whitespace().next()?.to_string();
    let mode = lines.next()?; // primeira linha de modo: a resolução atual/preferida
    let mut cur = 0.0;
    let mut max = 0.0f64;
    for tok in mode.split_whitespace().skip(1) {
        let star = tok.contains('*');
        if let Ok(v) = tok.trim_matches(|c| c == '*' || c == '+').parse::<f64>() {
            max = max.max(v);
            if star {
                cur = v;
            }
        }
    }
    (max > 0.0).then_some((out, cur, max))
}

fn set_rate(hz: f64, high: bool) {
    let x = sh("xrandr", &[]);
    let Some((out, cur, max)) = parse_panel_rates(&x) else { return };
    let want = if high { max } else { hz };
    if (cur - want).abs() < 0.5 {
        return;
    }
    let _ = Command::new("xrandr").args(["--output", &out, "--rate", &format!("{want}")]).stderr(Stdio::null()).status();
}

fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send").args(["-a", "Nori", "-t", "2500", title, body]).stderr(Stdio::null()).status();
}

/// Efeitos fora dos arquivos, na transição `antes -> agora`.
fn side_effects(s: &Settings, before: &str, now: &str) {
    if before == now {
        return;
    }
    // taxa de atualização
    if now == "bateria" && s.perf.battery_hz > 0 {
        write_state("perf-hz", "1");
        set_rate(s.perf.battery_hz as f64, false);
    } else if read_state("perf-hz") == "1" {
        set_rate(0.0, true);
        let _ = std::fs::remove_file(st("perf-hz"));
    }
    // perfil de energia do sistema: guarda o que estava e devolve ao sair da bateria
    if now == "bateria" && s.perf.power_profile {
        let cur = sh("powerprofilesctl", &["get"]);
        if !cur.is_empty() && cur != "power-saver" {
            write_state("perf-prof", &cur);
        }
        let _ = Command::new("powerprofilesctl").args(["set", "power-saver"]).stderr(Stdio::null()).status();
    } else if before == "bateria" {
        let prev = read_state("perf-prof");
        if !prev.is_empty() {
            let _ = Command::new("powerprofilesctl").args(["set", &prev]).stderr(Stdio::null()).status();
            let _ = std::fs::remove_file(st("perf-prof"));
        }
    }
    // apresentação: não perturbe + caffeine (e só desfaz o que ela mesma ligou)
    if now == "apresentacao" {
        let dnd_was = sh("dunstctl", &["is-paused"]) == "true";
        let caf_was = crate::notif::caffeine_on();
        write_state("perf-pres", &format!("{} {}", dnd_was as u8, caf_was as u8));
        let _ = Command::new("dunstctl").args(["set-paused", "true"]).status();
        let _ = crate::notif::caffeine_set(true);
    } else if before == "apresentacao" {
        let v = read_state("perf-pres");
        let mut it = v.split_whitespace();
        let (dnd_was, caf_was) = (it.next() == Some("1"), it.next() == Some("1"));
        if !dnd_was {
            let _ = Command::new("dunstctl").args(["set-paused", "false"]).status();
        }
        if !caf_was {
            let _ = crate::notif::caffeine_set(false);
        }
        let _ = std::fs::remove_file(st("perf-pres"));
    }
    // wallpaper em vídeo: para ou volta
    if still_video(before) != still_video(now) {
        crate::apply::restore_wallpaper();
    }
}

/// Sincroniza o sistema com o perfil que vale agora (chamado ao trocar de perfil e quando a fonte de energia muda).
/// Devolve o nome do perfil efetivo.
pub fn sync(s: &Settings, reload: bool) -> Result<String> {
    let now = effective(s);
    let before = read_state("perf-last");
    let before = if before.is_empty() { "estiloso".into() } else { before };
    write_state("perf-last", &now);
    side_effects(s, &before, &now);
    crate::apply::run(s, reload)?;
    Ok(now)
}

pub fn set_mode(mode: &str) -> Result<()> {
    if !MODES.contains(&mode) {
        bail!("perfil desconhecido: {mode} (use {})", MODES.join(" | "));
    }
    let mut s = Settings::load()?;
    s.perf.mode = mode.to_string();
    s.save()?;
    let now = sync(&s, std::env::var_os("SERP_NO_RELOAD").is_none())?;
    let extra = if mode == "auto" { format!(" (agora: {})", label(&now)) } else { String::new() };
    notify(&format!("Perfil: {}{extra}", label(mode)), describe(mode));
    println!("perfil: {mode}{extra}");
    Ok(())
}

/// Passa para o próximo perfil da lista (para um atalho de tecla única).
pub fn cycle() -> Result<()> {
    let s = Settings::load()?;
    let i = MODES.iter().position(|m| *m == s.perf.mode).map(|i| i + 1).unwrap_or(0);
    set_mode(MODES[i % MODES.len()])
}

/// Menu (rofi) para escolher o perfil.
pub fn menu() -> Result<()> {
    use std::io::Write;
    let s = Settings::load()?;
    let now = effective(&s);
    let lines: Vec<String> = MODES
        .iter()
        .map(|m| {
            let mark = if *m == s.perf.mode { "●" } else { " " };
            let sub = if *m == "auto" { format!("{}  (agora: {})", describe(m), label(&now)) } else { describe(m).to_string() };
            format!("{mark}  {:<13} {sub}", label(m))
        })
        .collect();
    let theme = paths::root().join("rofi/launcher.rasi");
    let mut child = Command::new("rofi")
        .args(["-dmenu", "-i", "-format", "i", "-p", "Perfil", "-theme"])
        .arg(&theme)
        .args(["-theme-str", "mode-switcher { enabled: false; } listview { lines: 5; }"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    child.stdin.as_mut().unwrap().write_all(lines.join("\n").as_bytes())?;
    drop(child.stdin.take());
    let out = child.wait_with_output()?;
    if let Some(i) = String::from_utf8_lossy(&out.stdout).trim().parse::<usize>().ok().filter(|i| *i < MODES.len()) {
        set_mode(MODES[i])?;
    }
    Ok(())
}

pub fn status() -> Result<()> {
    let s = Settings::load()?;
    let now = effective(&s);
    println!("perfil: {} · efetivo: {} · {}", s.perf.mode, now, if on_battery() { "na bateria" } else { "na tomada" });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_vira_bateria_so_desconectado() {
        let s = Settings::default();
        assert_eq!(effective_name(&s, false), "estiloso");
        assert_eq!(effective_name(&s, true), "bateria");
        let mut s2 = Settings::default();
        s2.perf.on_battery = "rapido".into();
        assert_eq!(effective_name(&s2, true), "rapido");
        s2.perf.mode = "apresentacao".into();
        assert_eq!(effective_name(&s2, true), "apresentacao", "perfil manual ignora a bateria");
        s2.perf.mode = "lixo".into();
        assert_eq!(effective_name(&s2, false), "estiloso");
    }

    #[test]
    fn camadas_dos_perfis() {
        let base = Settings::default();
        let mut e = base.clone();
        overlay(&mut e, "estiloso");
        assert_eq!(e, base, "estiloso não muda nada");
        let mut r = base.clone();
        r.motion.open_ms = 1140;
        overlay(&mut r, "rapido");
        assert!(!r.appearance.blur && r.motion.open_ms <= 160 && r.appearance.animations);
        let mut b = base.clone();
        overlay(&mut b, "bateria");
        assert!(!b.appearance.blur && !b.appearance.shadows && !b.appearance.animations && b.bar.ws_anim_ms == 0);
        let mut p = base.clone();
        overlay(&mut p, "apresentacao");
        assert!(!p.appearance.animations && p.appearance.blur == base.appearance.blur);
        // rápido nunca AUMENTA um tempo que já era menor
        let mut q = base.clone();
        q.motion.open_ms = 50;
        overlay(&mut q, "rapido");
        assert_eq!(q.motion.open_ms, 50);
    }

    #[test]
    fn taxas_do_painel_interno() {
        let x = "Screen 0: minimum 320 x 200\neDP connected primary 1920x1080+0+0 (normal) 344mm x 194mm\n   1920x1080     60.00*+  48.00  \n   1680x1050     60.00  \nHDMI-A-0 connected 1366x768+1920+0\n   1366x768      60.00*+\n";
        assert_eq!(parse_panel_rates(x), Some(("eDP".into(), 60.0, 60.0)));
        let y = "eDP connected primary 1920x1080+0+0\n   1920x1080    144.00*+  60.00  48.00\n";
        assert_eq!(parse_panel_rates(y), Some(("eDP".into(), 144.0, 144.0)));
        assert_eq!(parse_panel_rates("HDMI-A-0 connected\n   1920x1080 60.00*\n"), None);
    }
}
