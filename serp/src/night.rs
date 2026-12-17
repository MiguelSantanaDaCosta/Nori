// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Modo noturno (filtro de luz azul). Usa o redshift como motor: horário fixo, transição suave
//! e temperatura/brilho configuráveis, sem precisar de localização.
use crate::{config::Settings, paths};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub fn conf_path() -> PathBuf {
    paths::root().join("generated/redshift.conf")
}

/// "HH:MM" válido -> minutos do dia
pub fn parse_hhmm(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub fn fmt_hhmm(min: u32) -> String {
    let min = min % (24 * 60);
    format!("{:02}:{:02}", min / 60, min % 60)
}

/// Valida o texto digitado pelo usuário.
pub fn validate_time(t: &str) -> Result<()> {
    if parse_hhmm(t).is_none() {
        bail!("horário inválido '{t}': use HH:MM (ex.: 20:30)");
    }
    Ok(())
}

/// Conteúdo do redshift.conf para as configurações.
pub fn render_conf(s: &Settings) -> String {
    let n = &s.night;
    let start = parse_hhmm(&n.start).unwrap_or(20 * 60);
    let end = parse_hhmm(&n.end).unwrap_or(6 * 60 + 30);
    // transição de pelo menos 1 minuto (o redshift exige um intervalo)
    let t = n.transition_min.max(1);
    let temp_night = n.temperature.clamp(1000, 6500);
    let temp_day = n.day_temperature.clamp(temp_night, 6500);
    let br = (n.brightness.clamp(10, 100) as f32) / 100.0;
    // o redshift exige amanhecer < anoitecer no mesmo dia. Se a noite começa DEPOIS da meia-noite (início <= fim, ex.: 00:00-06:30),
    // o anoitecer vira 23:58 (a noite começa 2 minutos antes da meia-noite, o mais perto que o redshift permite).
    let (start, t_dusk) = if start <= end { (23 * 60 + 57, 1) } else { (start, t) };
    format!(
        "; GERADO pelo serp - nao edite\n[redshift]\ntemp-day={temp_day}\ntemp-night={temp_night}\nbrightness-day=1.0\nbrightness-night={br:.2}\ntransition=1\nfade=1\nadjustment-method=randr\n\ndawn-time={}-{}\ndusk-time={}-{}\n",
        fmt_hhmm(end),
        fmt_hhmm(end + t),
        fmt_hhmm(start),
        fmt_hhmm(start + t_dusk),
    )
}

fn running() -> bool {
    Command::new("pgrep").args(["-u", &crate::paths::uid(), "-x", "redshift"]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn in_session() -> bool {
    std::env::var_os("SERP_NO_RELOAD").is_none() && Command::new("pgrep").args(["-u", &crate::paths::uid(), "-x", "bspwm"]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

pub fn stop() {
    set_manual(None);
    let _ = Command::new("pkill").args(["-u", &crate::paths::uid(), "-x", "redshift"]).status();
    // devolve a cor normal (o redshift não restaura sozinho ao ser morto com SIGKILL)
    let _ = Command::new("redshift").args(["-x"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

pub fn start() -> Result<()> {
    set_manual(None);
    if running() {
        let _ = Command::new("pkill").args(["-u", &crate::paths::uid(), "-x", "redshift"]).status();
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Command::new("setsid")
        .args(["-f", "redshift", "-c"])
        .arg(conf_path())
        .args(["-m", "randr"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("não consegui iniciar o redshift (instalado?)")?;
    Ok(())
}

fn manual_file() -> PathBuf {
    paths::state_dir().join("night-manual")
}

/// Troca manual em vigor: Some(true) = forçada ligada, Some(false) = forçada desligada, None = segue a agenda das configurações.
pub fn manual() -> Option<bool> {
    match std::fs::read_to_string(manual_file()).ok()?.trim() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn set_manual(v: Option<bool>) {
    let _ = std::fs::create_dir_all(paths::state_dir());
    match v {
        Some(b) => {
            let _ = std::fs::write(manual_file(), if b { "on" } else { "off" });
        }
        None => {
            let _ = std::fs::remove_file(manual_file());
        }
    }
}

/// Pela agenda (início/fim da noite), é noite agora?
pub fn scheduled_night(s: &Settings) -> bool {
    let mut e = s.clone();
    crate::schedule::overlay(&mut e);
    crate::schedule::period_at(&e.night.end, &e.night.start, crate::schedule::now_minutes()) == "night"
}

/// O filtro está ativo AGORA? Vale a troca manual; sem ela, depende da agenda e do redshift rodando.
pub fn is_on(s: &Settings) -> bool {
    match manual() {
        Some(b) => b,
        None => s.night.enabled && running() && scheduled_night(s),
    }
}

/// Aplica o filtro fixo (sem agenda), com a temperatura e o brilho configurados.
fn force_on(s: &Settings) -> Result<()> {
    let _ = Command::new("pkill").args(["-u", &crate::paths::uid(), "-x", "redshift"]).status();
    std::thread::sleep(std::time::Duration::from_millis(250));
    let n = &s.night;
    let st = Command::new("redshift")
        .args(["-P", "-O"])
        .arg(n.temperature.clamp(1000, 6500).to_string())
        .args(["-b", &format!("{:.2}", n.brightness.clamp(10, 100) as f32 / 100.0)])
        .args(["-m", "randr"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("redshift")?;
    if !st.success() {
        bail!("o redshift recusou (há um servidor X? o driver suporta gama?)");
    }
    Ok(())
}

/// Reaplica conforme as configurações (liga, reinicia ou desliga). Só dentro de uma sessão bspwm.
/// Uma troca manual (Super+N, central de controle) é respeitada até você pedir `night auto`.
pub fn restart(s: &Settings) {
    if !in_session() || manual().is_some() {
        return;
    }
    if s.night.enabled {
        let _ = start();
    } else if running() {
        stop();
    }
}

/// Volta a seguir a agenda das configurações.
pub fn auto(s: &Settings) -> Result<()> {
    set_manual(None);
    let _ = Command::new("redshift").args(["-x"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if s.night.enabled {
        std::fs::write(conf_path(), render_conf(s))?;
        start()
    } else {
        stop();
        Ok(())
    }
}

/// Liga/desliga o filtro agora, MESMO contra a agenda: ligado de dia fica ligado, desligado à noite fica desligado,
/// até você pedir `night auto` (botão direito no cartão da central) ou mudar as configurações do modo noturno.
pub fn toggle(s: &Settings) -> Result<()> {
    crate::hooks::run("night", &[("SERP_NIGHT", if is_on(s) { "off" } else { "on" }.to_string())]);
    if is_on(s) {
        stop(); // mata o redshift e devolve a cor normal
        set_manual(Some(false));
    } else {
        std::fs::write(conf_path(), render_conf(s))?;
        force_on(s)?;
        set_manual(Some(true));
    }
    Ok(())
}

/// Mostra o filtro por alguns segundos para ajustar a intensidade, e volta ao normal.
pub fn preview(s: &Settings, secs: u64) -> Result<()> {
    let was = running();
    if was {
        let _ = Command::new("pkill").args(["-u", &crate::paths::uid(), "-x", "redshift"]).status();
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let n = &s.night;
    let st = Command::new("redshift")
        .args(["-P", "-O"])
        .arg(n.temperature.clamp(1000, 6500).to_string())
        .args(["-b", &format!("{:.2}", n.brightness.clamp(10, 100) as f32 / 100.0)])
        .args(["-m", "randr"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .context("redshift")?;
    if !st.success() {
        bail!("o redshift recusou (há um servidor X? o driver suporta gama?)");
    }
    std::thread::sleep(std::time::Duration::from_secs(secs));
    let _ = Command::new("redshift").args(["-x"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if was || s.night.enabled {
        start()?;
    }
    Ok(())
}

/// Dispara a pré-visualização em segundo plano (para a TUI não travar), com os valores indicados.
pub fn preview_detached(s: &Settings) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new("setsid")
            .arg("-f")
            .arg(exe)
            .args(["night", "preview", "6", "--temp", &s.night.temperature.to_string(), "--brightness", &s.night.brightness.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Estado atual segundo o redshift: (período, temperatura).
pub fn status() -> String {
    let out = Command::new("redshift").args(["-p", "-c"]).arg(conf_path()).output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.contains("Period") || l.contains("temperature") || l.contains("Brightness")).collect::<Vec<_>>().join(" | "),
        Err(e) => format!("redshift indisponível: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noite_depois_da_meia_noite_gera_horarios_validos() {
        let mut s = Settings::default();
        s.night.start = "00:00".into();
        s.night.end = "06:30".into();
        let c = render_conf(&s);
        assert!(c.contains("dawn-time=06:30-"), "{c}");
        assert!(c.contains("dusk-time=23:57-23:58"), "{c}");
        s.night.start = "20:00".into();
        let c2 = render_conf(&s);
        assert!(c2.contains("dusk-time=20:00-"), "{c2}");
    }

    #[test]
    fn horarios() {
        assert_eq!(parse_hhmm("20:30"), Some(1230));
        assert_eq!(parse_hhmm("6:05"), Some(365));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("abc"), None);
        assert_eq!(fmt_hhmm(24 * 60 + 5), "00:05");
    }

    #[test]
    fn conf_com_transicao_e_virada_de_dia() {
        let mut s = Settings::default();
        s.night.start = "23:45".into();
        s.night.end = "06:00".into();
        s.night.transition_min = 30;
        s.night.temperature = 3000;
        s.night.brightness = 80;
        let c = render_conf(&s);
        assert!(c.contains("temp-night=3000"));
        assert!(c.contains("brightness-night=0.80"));
        assert!(c.contains("dusk-time=23:45-00:15"), "{c}");
        assert!(c.contains("dawn-time=06:00-06:30"), "{c}");
    }

    #[test]
    fn conf_so_usa_comentarios_com_ponto_e_virgula() {
        // o parser do redshift rejeita linhas que começam com '#' ("Malformed assignment")
        let c = render_conf(&Settings::default());
        assert!(c.lines().all(|l| !l.trim_start().starts_with('#')), "{c}");
        assert!(c.is_ascii(), "só ASCII para o parser simples do redshift");
    }

    #[test]
    fn transicao_zero_vira_um_minuto() {
        let mut s = Settings::default();
        s.night.transition_min = 0;
        assert!(render_conf(&s).contains("dusk-time=20:00-20:01"));
    }
}
