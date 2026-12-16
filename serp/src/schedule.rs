//! Tema por horário: claro de dia, escuro à noite, com wallpaper (arquivo ou pasta) e luz noturna por período.
//!
//! Como no perfil de desempenho, o `settings.toml` não muda: o período vira uma camada por cima das configurações na hora de gerar
//! os arquivos (`overlay`). Um vigia leve (`serp schedule watch`) detecta a virada do período, troca o wallpaper e reaplica.
//! Alternar o tema à mão (Super+Ctrl+T) vale só até a próxima virada.
use crate::{config::Settings, paths};
use anyhow::Result;
use std::process::{Command, Stdio};
use std::time::Duration;

/// "07:30" -> minutos desde a meia-noite.
pub fn parse_hm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// "day" ou "night" para o minuto do dia `now` (o período da noite pode atravessar a meia-noite).
pub fn period_at(day_start: &str, night_start: &str, now: u32) -> &'static str {
    let (d, n) = (parse_hm(day_start).unwrap_or(7 * 60), parse_hm(night_start).unwrap_or(19 * 60));
    let day = if d <= n { now >= d && now < n } else { now >= d || now < n };
    if day { "day" } else { "night" }
}

pub(crate) fn now_minutes() -> u32 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_hour * 60 + tm.tm_min) as u32
    }
}

pub fn period(s: &Settings) -> &'static str {
    period_at(&s.schedule.day_start, &s.schedule.night_start, now_minutes())
}

fn state(name: &str) -> std::path::PathBuf {
    paths::state_dir().join(name)
}

/// Troca manual do tema: vale até a próxima virada de período.
pub fn set_manual(period: &str, light: bool) {
    let _ = std::fs::create_dir_all(paths::state_dir());
    let _ = std::fs::write(state("schedule-manual"), format!("{period} {}", if light { "light" } else { "dark" }));
}

fn manual_for(period: &str) -> Option<bool> {
    let t = std::fs::read_to_string(state("schedule-manual")).ok()?;
    let (p, m) = t.trim().split_once(' ')?;
    (p == period).then_some(m == "light")
}

/// O tema efetivo agora é claro? (para o atalho de alternar)
pub fn is_light(s: &Settings) -> bool {
    let per = period(s);
    manual_for(per).unwrap_or(per == "day")
}

/// Camada do período sobre as configurações (usada ao gerar os arquivos).
pub fn overlay(s: &mut Settings) {
    if !s.schedule.enabled {
        return;
    }
    let per = period(s);
    let light = manual_for(per).unwrap_or(per == "day");
    s.theme.mode = if light { "light" } else { "dark" }.into();
    if !s.theme.matugen {
        if let Some(p) = crate::palette::pair(&s.theme.static_theme, light) {
            s.theme.static_theme = p.into();
        }
    }
    if s.schedule.night_light {
        // a luz noturna acompanha o mesmo relógio: acende quando a noite começa e apaga quando o dia começa
        s.night.enabled = true;
        s.night.start = s.schedule.night_start.clone();
        s.night.end = s.schedule.day_start.clone();
    }
}

/// Wallpaper do período: o arquivo, ou um sorteado da pasta.
pub fn wallpaper_for(s: &Settings, per: &str) -> Option<String> {
    let p = if per == "day" { &s.schedule.day_wallpaper } else { &s.schedule.night_wallpaper };
    if p.trim().is_empty() {
        return None;
    }
    let path = paths::expand(p);
    if path.is_dir() {
        let imgs = crate::apply::list_images(&path);
        if imgs.is_empty() {
            return None;
        }
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize).unwrap_or(0);
        return Some(imgs[n % imgs.len()].display().to_string());
    }
    path.exists().then(|| path.display().to_string())
}

fn notify(title: &str) {
    let _ = Command::new("notify-send").args(["-a", "Nori", "-t", "2500", title]).stderr(Stdio::null()).status();
}

/// Se o período mudou desde a última vez: troca o wallpaper (ou só reaplica) e avisa. `force` ignora o estado guardado.
pub fn tick(force: bool) -> Result<bool> {
    let s = Settings::load()?;
    if !s.schedule.enabled {
        return Ok(false);
    }
    let per = period(&s);
    let last = std::fs::read_to_string(state("schedule-last")).unwrap_or_default();
    if !force && last.trim() == per {
        return Ok(false);
    }
    let _ = std::fs::create_dir_all(paths::state_dir());
    let _ = std::fs::write(state("schedule-last"), per);
    let _ = std::fs::remove_file(state("schedule-manual")); // virou o período: a troca manual perde o efeito
    let reload = std::env::var_os("SERP_NO_RELOAD").is_none();
    match wallpaper_for(&s, per) {
        Some(w) => {
            let eff = crate::perf::effective_settings(&s);
            let mut e2 = eff.clone();
            overlay(&mut e2);
            crate::apply::change_wallpaper(&e2, &w)?;
            if reload {
                crate::apply::run(&s, true)?;
            }
        }
        None => {
            crate::apply::run(&s, reload)?;
        }
    }
    if reload {
        notify(if per == "day" { "Bom dia — tema claro" } else { "Boa noite — tema escuro" });
    }
    Ok(true)
}

fn pid_file() -> std::path::PathBuf {
    state("schedule.pid")
}

pub fn running() -> bool {
    std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<u32>().ok()).map(|pid| std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("schedule")).unwrap_or(false)).unwrap_or(false)
}

pub fn start() {
    if running() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new("setsid").arg("-f").arg(exe).args(["schedule", "watch"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

pub fn stop() {
    if let Some(pid) = std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<u32>().ok()) {
        if running() {
            let _ = Command::new("kill").arg(pid.to_string()).status();
        }
    }
    let _ = std::fs::remove_file(pid_file());
}

pub fn watch() -> Result<()> {
    if running() {
        anyhow::bail!("já está rodando");
    }
    let _ = std::fs::create_dir_all(paths::state_dir());
    std::fs::write(pid_file(), std::process::id().to_string())?;
    loop {
        // relê a cada volta: ligar/desligar ou mudar os horários vale sem reiniciar
        if let Err(e) = tick(false) {
            eprintln!("schedule: {e:#}");
        }
        std::thread::sleep(Duration::from_secs(20));
    }
}

pub fn status() -> Result<()> {
    let s = Settings::load()?;
    if !s.schedule.enabled {
        println!("tema por horário: desligado");
        return Ok(());
    }
    let per = period(&s);
    println!("tema por horário: ligado · agora: {} ({}) · dia {} · noite {}", if per == "day" { "dia" } else { "noite" }, if manual_for(per).is_some() { "troca manual" } else { "automático" }, s.schedule.day_start, s.schedule.night_start);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horas_validas_e_invalidas() {
        assert_eq!(parse_hm("07:30"), Some(450));
        assert_eq!(parse_hm("00:00"), Some(0));
        assert_eq!(parse_hm("24:00"), None);
        assert_eq!(parse_hm("7h"), None);
    }

    #[test]
    fn periodo_dia_e_noite_inclusive_atravessando_a_meia_noite() {
        assert_eq!(period_at("07:00", "19:00", 6 * 60 + 59), "night");
        assert_eq!(period_at("07:00", "19:00", 7 * 60), "day");
        assert_eq!(period_at("07:00", "19:00", 18 * 60 + 59), "day");
        assert_eq!(period_at("07:00", "19:00", 19 * 60), "night");
        assert_eq!(period_at("07:00", "19:00", 0), "night");
        // dia que "atravessa" a meia-noite (turno da noite): 20:00 até 06:00
        assert_eq!(period_at("20:00", "06:00", 23 * 60), "day");
        assert_eq!(period_at("20:00", "06:00", 12 * 60), "night");
        // horas inválidas caem no padrão 07:00/19:00
        assert_eq!(period_at("xx", "yy", 12 * 60), "day");
    }

    #[test]
    fn camada_desligada_nao_muda_nada() {
        let base = Settings::default();
        let mut e = base.clone();
        overlay(&mut e);
        assert_eq!(e, base);
    }

    #[test]
    fn camada_ligada_escolhe_o_modo_e_sincroniza_a_luz_noturna() {
        let mut s = Settings::default();
        s.schedule.enabled = true;
        s.schedule.night_light = true;
        s.schedule.day_start = "00:00".into();
        s.schedule.night_start = "23:59".into(); // quase sempre dia
        let _ = std::fs::remove_file(paths::state_dir().join("schedule-manual"));
        let mut e = s.clone();
        overlay(&mut e);
        assert!(e.theme.mode == "light" || e.theme.mode == "dark");
        assert!(e.night.enabled);
        assert_eq!((e.night.start.as_str(), e.night.end.as_str()), ("23:59", "00:00"));
    }
}
