// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Volume geral e mudo (`serp audio …`), para a barra e para os atalhos de teclado.
//!
//! Escrito do zero a partir de duas fontes: a interface que o resto do Nori consome (comandos `toggle|up|down|status|watch`, o JSON
//! `{"v":70,"l":2,"m":false}` lido pelo eww) e a documentação pública do `wpctl` (WirePlumber) e do `pactl` (PulseAudio/PipeWire-Pulse).
//! Nenhum código de terceiros foi copiado ou traduzido.
//!
//! Backends: `wpctl` quando existe, senão `pactl`. O volume é sempre um inteiro de 0 a 100 (acima de 100 % é limitado ao exibir e ao ajustar).
use anyhow::{Context as _, Result, bail};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Wpctl,
    Pactl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// 0–100
    pub volume: u32,
    pub muted: bool,
}

const WP_SINK: &str = "@DEFAULT_AUDIO_SINK@";
const PA_SINK: &str = "@DEFAULT_SINK@";
const DEFAULT_STEP: i32 = 5;

fn in_path(prog: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

/// Escolhe o backend disponível (`wpctl` primeiro).
pub fn detect() -> Result<Backend> {
    if in_path("wpctl") {
        Ok(Backend::Wpctl)
    } else if in_path("pactl") {
        Ok(Backend::Pactl)
    } else {
        bail!("nem wpctl nem pactl encontrados: instale wireplumber (wpctl) ou libpulse (pactl)")
    }
}

fn stdout_of(prog: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(prog).args(args).stderr(Stdio::null()).output().with_context(|| format!("executando {prog}"))?;
    if !out.status.success() {
        bail!("{prog} {} falhou ({})", args.join(" "), out.status);
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run_quiet(prog: &str, args: &[&str]) -> Result<()> {
    let st = Command::new(prog).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().with_context(|| format!("executando {prog}"))?;
    if !st.success() {
        bail!("{prog} {} falhou ({st})", args.join(" "));
    }
    Ok(())
}

// ───────────────────────── leitura ─────────────────────────
/// Saída de `wpctl get-volume`: `Volume: 0.70` ou `Volume: 0.70 [MUTED]` (fração, 1.00 = 100 %).
pub fn parse_wpctl(text: &str) -> Option<State> {
    let rest = text.trim().strip_prefix("Volume:")?;
    let frac: f64 = rest.split_whitespace().next()?.parse().ok()?;
    if !frac.is_finite() || frac < 0.0 {
        return None;
    }
    Some(State { volume: ((frac * 100.0).round() as u32).min(100), muted: rest.contains("[MUTED]") })
}

/// Primeiro valor em porcentagem de `pactl get-sink-volume` (ex.: `front-left: 45875 /  70% / -9.29 dB`).
pub fn parse_pactl_volume(text: &str) -> Option<u32> {
    let pos = text.find('%')?;
    let digits: String = text[..pos].chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse::<u32>().ok().map(|v| v.min(100))
}

/// `pactl get-sink-mute`: `Mute: yes` / `Mute: no`.
pub fn parse_pactl_mute(text: &str) -> bool {
    text.split(':').nth(1).is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "yes" | "sim"))
}

pub fn get_state(b: Backend) -> Result<State> {
    match b {
        Backend::Wpctl => parse_wpctl(&stdout_of("wpctl", &["get-volume", WP_SINK])?).context("saída inesperada do wpctl get-volume"),
        Backend::Pactl => {
            let volume = parse_pactl_volume(&stdout_of("pactl", &["get-sink-volume", PA_SINK])?).context("saída inesperada do pactl get-sink-volume")?;
            let muted = parse_pactl_mute(&stdout_of("pactl", &["get-sink-mute", PA_SINK])?);
            Ok(State { volume, muted })
        }
    }
}

// ───────────────────────── escrita ─────────────────────────
pub fn toggle(b: Backend) -> Result<()> {
    match b {
        Backend::Wpctl => run_quiet("wpctl", &["set-mute", WP_SINK, "toggle"]),
        Backend::Pactl => run_quiet("pactl", &["set-sink-mute", PA_SINK, "toggle"]),
    }
}

fn set_mute(b: Backend, on: bool) -> Result<()> {
    match b {
        Backend::Wpctl => run_quiet("wpctl", &["set-mute", WP_SINK, if on { "1" } else { "0" }]),
        Backend::Pactl => run_quiet("pactl", &["set-sink-mute", PA_SINK, if on { "1" } else { "0" }]),
    }
}

/// Volume resultante de somar `delta` pontos ao atual, sempre entre 0 e 100.
pub fn target_volume(cur: u32, delta: i32) -> u32 {
    (cur as i64 + delta as i64).clamp(0, 100) as u32
}

pub fn set_volume(b: Backend, v: u32) -> Result<()> {
    let v = v.min(100);
    match b {
        Backend::Wpctl => run_quiet("wpctl", &["set-volume", WP_SINK, &format!("{}.{:02}", v / 100, v % 100)]),
        Backend::Pactl => run_quiet("pactl", &["set-sink-volume", PA_SINK, &format!("{v}%")]),
    }
}

/// Soma `delta` ao volume; aumentar tira o mudo (como nas teclas de volume dos teclados).
pub fn change_volume(b: Backend, delta: i32) -> Result<()> {
    let st = get_state(b)?;
    set_volume(b, target_volume(st.volume, delta))?;
    if delta > 0 && st.muted {
        set_mute(b, false)?;
    }
    Ok(())
}

/// Passo em % dado na linha de comando (`serp audio up 10`); sem argumento, 5.
pub fn parse_step(arg: Option<&str>) -> Result<i32> {
    match arg {
        None => Ok(DEFAULT_STEP),
        Some(t) => match t.trim().parse::<i32>() {
            Ok(n) if (0..=100).contains(&n) => Ok(n),
            _ => bail!("passo inválido '{t}': use um número de 0 a 100"),
        },
    }
}

// ───────────────────────── apresentação ─────────────────────────
/// Faixa do ícone na barra (índice nos três ícones baixo/médio/alto): terços de 34 %, como a barra sempre usou.
pub fn level(volume: u32) -> usize {
    (volume / 34).min(2) as usize
}

/// Uma linha para humanos: `󰕾 70%`, `󰖀 20%` ou `󰝟 mudo`.
pub fn format_status(s: &State) -> String {
    if s.muted {
        return "󰝟 mudo".to_string();
    }
    let icon = ["󰕿", "󰖀", "󰕾"][level(s.volume)];
    format!("{icon} {}%", s.volume)
}

/// JSON da barra: `{"v":70,"l":2,"m":false}`.
pub fn format_json(s: &State) -> String {
    format!("{{\"v\":{},\"l\":{},\"m\":{}}}", s.volume, level(s.volume), s.muted)
}

fn line(s: &State, json: bool) -> String {
    if json { format_json(s) } else { format_status(s) }
}

// ───────────────────────── watch ─────────────────────────
fn emit(out: &mut impl Write, text: &str) -> bool {
    writeln!(out, "{text}").and_then(|_| out.flush()).is_ok()
}

/// Imprime o estado atual e uma nova linha a cada mudança. Usa `pactl subscribe` (eventos); sem ele, ou se ele terminar, consulta a cada segundo.
/// Termina quando a saída fecha (a barra foi encerrada). Sem eventos, a consulta é a cada 300 ms.
pub fn watch(b: Backend, json: bool) -> Result<()> {
    // se quem me iniciou morrer (a barra, um script), eu também: nunca fico órfão consumindo CPU
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
    }
    let mut out = std::io::stdout();
    let mut last: Option<State> = None;
    let mut refresh = |out: &mut std::io::Stdout| -> bool {
        if let Ok(s) = get_state(b) {
            if last != Some(s) {
                last = Some(s);
                return emit(out, &line(&s, json));
            }
        }
        true
    };
    if !refresh(&mut out) {
        return Ok(());
    }
    loop {
        let sub = if in_path("pactl") {
            use std::os::unix::process::CommandExt;
            let mut c = Command::new("pactl");
            c.arg("subscribe").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
            // o `pactl subscribe` também morre junto comigo
            unsafe {
                c.pre_exec(|| {
                    libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                    Ok(())
                });
            }
            c.spawn().ok()
        } else {
            None
        };
        match sub {
            Some(mut child) => {
                if let Some(stdout) = child.stdout.take() {
                    for l in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
                        if (l.contains(" sink ") || l.contains("server")) && !refresh(&mut out) {
                            let _ = child.kill();
                            return Ok(());
                        }
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
                std::thread::sleep(Duration::from_secs(1)); // o servidor de som reiniciou: tenta de novo
            }
            None => {
                std::thread::sleep(Duration::from_millis(300));
                if !refresh(&mut out) {
                    return Ok(());
                }
            }
        }
    }
}

// ───────────────────────── linha de comando ─────────────────────────
pub fn run_cmd(action: &str, rest: &[String], json: bool) -> Result<()> {
    match action {
        "panel" => return crate::audiopanel::run(),
        "eq" => return crate::eq::run_cmd(rest),
        _ => {}
    }
    let b = detect()?;
    match action {
        "toggle" => toggle(b),
        "up" => change_volume(b, parse_step(rest.first().map(String::as_str))?),
        "down" => change_volume(b, -parse_step(rest.first().map(String::as_str))?),
        "status" => {
            println!("{}", line(&get_state(b)?, json));
            Ok(())
        }
        "watch" => watch(b, json),
        other => bail!("uso: serp audio <toggle|up [N]|down [N]|status [--json]|watch [--json]|panel|eq …> (recebi '{other}')"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_a_saida_do_wpctl() {
        assert_eq!(parse_wpctl("Volume: 0.70\n"), Some(State { volume: 70, muted: false }));
        assert_eq!(parse_wpctl("Volume: 0.35 [MUTED]\n"), Some(State { volume: 35, muted: true }));
        assert_eq!(parse_wpctl("Volume: 1.50\n").unwrap().volume, 100, "acima de 100 % é limitado");
        assert_eq!(parse_wpctl("Volume: 0.00").unwrap().volume, 0);
        assert_eq!(parse_wpctl("lixo"), None);
        assert_eq!(parse_wpctl(""), None);
        assert_eq!(parse_wpctl("Volume: abc"), None);
    }

    #[test]
    fn le_a_saida_do_pactl() {
        assert_eq!(parse_pactl_volume("Volume: front-left: 45875 /  70% / -9.29 dB,   front-right: 45875 /  70% / -9.29 dB"), Some(70));
        assert_eq!(parse_pactl_volume("Volume: mono: 65536 / 100% / 0.00 dB"), Some(100));
        assert_eq!(parse_pactl_volume("Volume: mono: 90000 / 137% / 8.0 dB"), Some(100));
        assert_eq!(parse_pactl_volume("sem porcentagem"), None);
        assert!(parse_pactl_mute("Mute: yes"));
        assert!(parse_pactl_mute("Mute: sim"), "pactl em português");
        assert!(!parse_pactl_mute("Mute: no"));
        assert!(!parse_pactl_mute(""));
    }

    #[test]
    fn volume_alvo_fica_entre_0_e_100() {
        assert_eq!(target_volume(98, 5), 100);
        assert_eq!(target_volume(3, -5), 0);
        assert_eq!(target_volume(50, 5), 55);
        assert_eq!(target_volume(50, -50), 0);
        assert_eq!(target_volume(0, i32::MIN), 0, "sem estouro");
        assert_eq!(target_volume(100, i32::MAX), 100);
    }

    #[test]
    fn passo_da_linha_de_comando() {
        assert_eq!(parse_step(None).unwrap(), 5);
        assert_eq!(parse_step(Some("10")).unwrap(), 10);
        assert_eq!(parse_step(Some(" 7 ")).unwrap(), 7);
        assert!(parse_step(Some("-3")).is_err());
        assert!(parse_step(Some("abc")).is_err());
        assert!(parse_step(Some("101")).is_err());
    }

    #[test]
    fn formatos_para_a_barra() {
        assert_eq!(format_json(&State { volume: 70, muted: false }), r#"{"v":70,"l":2,"m":false}"#);
        assert_eq!(format_json(&State { volume: 20, muted: false }), r#"{"v":20,"l":0,"m":false}"#);
        assert_eq!(format_json(&State { volume: 40, muted: false }), r#"{"v":40,"l":1,"m":false}"#);
        assert_eq!(format_json(&State { volume: 5, muted: true }), r#"{"v":5,"l":0,"m":true}"#);
        let v: serde_json::Value = serde_json::from_str(&format_json(&State { volume: 33, muted: false })).unwrap();
        assert_eq!((v["v"].as_u64(), v["m"].as_bool()), (Some(33), Some(false)));
        assert_eq!(format_status(&State { volume: 70, muted: false }), "󰕾 70%");
        assert_eq!(format_status(&State { volume: 40, muted: false }), "󰖀 40%");
        assert_eq!(format_status(&State { volume: 20, muted: true }), "󰝟 mudo");
        // índice sempre válido para os três ícones da barra
        assert!((0..=100).all(|v| level(v) <= 2));
    }
}
