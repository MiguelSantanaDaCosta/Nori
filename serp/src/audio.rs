// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Módulo de áudio (toggle de mudo, volume e status) para a barra e os atalhos de teclado.
//! Baseado no `bspwm-audio` do Serpantinum.
//!
//!   serp audio toggle        alterna mudo / ativo
//!   serp audio up [N]        aumenta o volume (padrão 5 %)
//!   serp audio down [N]      diminui o volume (padrão 5 %)
//!   serp audio status [--json]   uma linha de texto (ou o JSON da barra)
//!   serp audio watch [--json]    imprime o status a cada mudança (a barra escuta isto)
//!   serp audio panel         painel com medidor de volume e equalizador de 10 bandas
//!   serp audio eq ...        equalizador (ver eq.rs)
//!
//! Backend: `wpctl` (PipeWire) se existir, senão `pactl` (PulseAudio). Sem `pamixer` nem `jq`.
use anyhow::{Result, anyhow, bail};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

const ICON_ON: &str = "󰕾";
const ICON_LOW: &str = "󰖀";
const ICON_MUTED: &str = "󰝟";
const MAX_VOL: u32 = 100;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Backend {
    Wpctl,
    Pactl,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct State {
    pub volume: u32,
    pub muted: bool,
}

fn run(cmd: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(cmd).args(args).stderr(Stdio::piped()).output().map_err(|e| anyhow!("falha ao executar {cmd}: {e}"))?;
    if !out.status.success() {
        bail!("{cmd} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn exists(cmd: &str) -> bool {
    Command::new(cmd).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().or_else(|_| Command::new(cmd).arg("--help").stdout(Stdio::null()).stderr(Stdio::null()).status()).is_ok()
}

pub fn detect() -> Result<Backend> {
    if exists("wpctl") {
        Ok(Backend::Wpctl)
    } else if exists("pactl") {
        Ok(Backend::Pactl)
    } else {
        bail!("nem wpctl nem pactl encontrados")
    }
}

/// Saída esperada: "Volume: 0.45" ou "Volume: 0.45 [MUTED]"
pub fn parse_wpctl(s: &str) -> Option<State> {
    let rest = s.trim().strip_prefix("Volume:")?.trim();
    let v: f64 = rest.split_whitespace().next()?.parse().ok()?;
    Some(State { volume: (v * 100.0).round() as u32, muted: rest.contains("[MUTED]") })
}

/// Pega o primeiro "NN%" da saída de `pactl get-sink-volume`.
pub fn parse_pactl_volume(s: &str) -> Option<u32> {
    s.split_whitespace().find_map(|t| t.strip_suffix('%').and_then(|n| n.parse().ok()))
}

/// "Mute: yes" / "Mute: no" (também aceita "Mudo: sim").
pub fn parse_pactl_mute(s: &str) -> bool {
    let l = s.to_lowercase();
    l.contains("yes") || l.contains("sim")
}

pub fn get_state(b: Backend) -> Result<State> {
    match b {
        Backend::Wpctl => {
            let out = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?;
            parse_wpctl(&out).ok_or_else(|| anyhow!("saída inesperada do wpctl: {out}"))
        }
        Backend::Pactl => {
            let vol = run("pactl", &["get-sink-volume", "@DEFAULT_SINK@"])?;
            let mute = run("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])?;
            Ok(State { volume: parse_pactl_volume(&vol).ok_or_else(|| anyhow!("saída inesperada do pactl: {vol}"))?, muted: parse_pactl_mute(&mute) })
        }
    }
}

pub fn toggle(b: Backend) -> Result<()> {
    match b {
        Backend::Wpctl => run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]),
        Backend::Pactl => run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]),
    }
    .map(|_| ())
}

pub fn target_volume(cur: u32, delta: i32) -> u32 {
    (cur as i32 + delta).clamp(0, MAX_VOL as i32) as u32
}

/// Define o volume absoluto (0 a 100) e tira o mudo.
pub fn set_volume(b: Backend, v: u32) -> Result<()> {
    let v = v.min(MAX_VOL);
    match b {
        Backend::Wpctl => {
            run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])?;
            run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{v}%")])
        }
        Backend::Pactl => {
            run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
            run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &format!("{v}%")])
        }
    }
    .map(|_| ())
}

pub fn change_volume(b: Backend, delta: i32) -> Result<()> {
    let new = target_volume(get_state(b)?.volume, delta);
    match b {
        Backend::Wpctl => {
            // mexer no volume tira o mudo, como em qualquer mixer
            run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])?;
            run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{new}%")])
        }
        Backend::Pactl => {
            run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
            run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &format!("{new}%")])
        }
    }
    .map(|_| ())
}

pub fn format_status(s: &State) -> String {
    if s.muted {
        format!("{ICON_MUTED} mudo")
    } else {
        format!("{} {}%", if s.volume < 40 { ICON_LOW } else { ICON_ON }, s.volume)
    }
}

/// JSON que a barra (eww) espera: volume, nível do ícone (0 a 2) e mudo.
pub fn format_json(s: &State) -> String {
    let l = (s.volume / 34).min(2);
    format!("{{\"v\":{},\"l\":{l},\"m\":{}}}", s.volume, s.muted)
}

fn line(s: &State, json: bool) -> String {
    if json { format_json(s) } else { format_status(s) }
}

pub fn parse_step(arg: Option<&str>) -> Result<i32> {
    match arg {
        None => Ok(5),
        Some(a) => a.parse::<i32>().map_err(|_| anyhow!("passo inválido: {a}")),
    }
}

/// Imprime o status a cada mudança. Com `pactl subscribe` reage na hora (sem consultar a cada instante); sem ele, consulta a cada 300 ms.
pub fn watch(b: Backend, json: bool) -> Result<()> {
    let mut last: Option<State> = None;
    let mut emit = |last: &mut Option<State>| {
        if let Ok(s) = get_state(b) {
            if last.as_ref() != Some(&s) {
                println!("{}", line(&s, json));
                *last = Some(s);
            }
        }
    };
    emit(&mut last);
    let child = Command::new("pactl").arg("subscribe").stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null()).spawn();
    if let Ok(mut ch) = child {
        if let Some(out) = ch.stdout.take() {
            for l in BufReader::new(out).lines().map_while(|l| l.ok()) {
                if l.contains("sink") || l.contains("server") {
                    emit(&mut last);
                }
            }
        }
        let _ = ch.wait();
    }
    // o `pactl subscribe` acabou ou não existe: consulta periódica
    loop {
        emit(&mut last);
        std::thread::sleep(Duration::from_millis(300));
    }
}

pub fn run_cmd(action: &str, rest: &[String], json: bool) -> Result<()> {
    // o painel e o equalizador não precisam de um backend de volume para existir
    match action {
        "panel" => return crate::audiopanel::run(),
        "eq" => return crate::eq::run_cmd(rest),
        _ => {}
    }
    let step = rest.first().map(String::as_str);
    let b = detect()?;
    match action {
        "toggle" => toggle(b),
        "up" => change_volume(b, parse_step(step)?),
        "down" => change_volume(b, -parse_step(step)?),
        "status" => {
            println!("{}", line(&get_state(b)?, json));
            Ok(())
        }
        "watch" => watch(b, json),
        o => bail!("uso: serp audio <toggle|up [N]|down [N]|status [--json]|watch [--json]|panel|eq ...> (recebi '{o}')"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wpctl_normal() {
        assert_eq!(parse_wpctl("Volume: 0.45\n"), Some(State { volume: 45, muted: false }));
    }

    #[test]
    fn wpctl_muted() {
        assert_eq!(parse_wpctl("Volume: 0.30 [MUTED]"), Some(State { volume: 30, muted: true }));
        assert_eq!(parse_wpctl("lixo"), None);
    }

    #[test]
    fn pactl_volume_and_mute() {
        let v = "Volume: front-left: 29491 /  45% / -20.00 dB,   front-right: 29491 /  45% / -20.00 dB";
        assert_eq!(parse_pactl_volume(v), Some(45));
        assert!(parse_pactl_mute("Mute: yes"));
        assert!(parse_pactl_mute("Mudo: sim"));
        assert!(!parse_pactl_mute("Mute: no"));
    }

    #[test]
    fn status_e_json() {
        assert_eq!(format_status(&State { volume: 50, muted: true }), "󰝟 mudo");
        assert_eq!(format_status(&State { volume: 70, muted: false }), "󰕾 70%");
        assert_eq!(format_status(&State { volume: 20, muted: false }), "󰖀 20%");
        assert_eq!(format_json(&State { volume: 70, muted: false }), r#"{"v":70,"l":2,"m":false}"#);
        assert_eq!(format_json(&State { volume: 10, muted: true }), r#"{"v":10,"l":0,"m":true}"#);
        let j: serde_json::Value = serde_json::from_str(&format_json(&State { volume: 55, muted: false })).unwrap();
        assert_eq!(j["l"], 1);
    }

    #[test]
    fn passo_e_limites() {
        assert_eq!(parse_step(None).unwrap(), 5);
        assert_eq!(parse_step(Some("10")).unwrap(), 10);
        assert!(parse_step(Some("x")).is_err());
        assert_eq!(target_volume(98, 5), 100, "nunca passa de 100");
        assert_eq!(target_volume(3, -5), 0, "nunca abaixo de 0");
        assert_eq!(target_volume(50, -5), 45);
    }
}
