// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Aviso de bateria baixa: um processo leve (`serp battery watch`) que lê /sys a cada 30 s e avisa uma vez por nível
//! (20 %, 10 %, 5 % por padrão) a cada descarga. A cada nível o aviso fica mais urgente; ao ligar o carregador, zera.
use crate::{config::Settings, paths};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Níveis ordenados do mais alto ao mais baixo, sem repetir e ignorando zeros.
pub fn levels(s: &Settings) -> Vec<u32> {
    let mut v: Vec<u32> = [s.battery.low, s.battery.very_low, s.battery.critical].into_iter().filter(|x| *x > 0 && *x <= 100).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v
}

/// Decide o que fazer a cada leitura. `last` = menor nível já avisado nesta descarga.
/// Devolve (nível a avisar agora, novo `last`).
pub fn decide(cap: u32, discharging: bool, levels: &[u32], last: Option<u32>) -> (Option<u32>, Option<u32>) {
    let top = levels.first().copied().unwrap_or(0);
    if !discharging || cap > top {
        return (None, None); // carregando (ou ainda acima do primeiro nível): nova descarga começa do zero
    }
    // o nível atual é o MENOR nível que ainda cobre a leitura (ex.: 8 % -> nível 10)
    let Some(t) = levels.iter().copied().filter(|l| cap <= *l).min() else { return (None, last) };
    match last {
        Some(l) if t >= l => (None, last),
        _ => (Some(t), Some(t)),
    }
}

/// (capacidade, descarregando?) da primeira bateria, se houver.
pub fn read() -> Option<(u32, bool)> {
    let rd = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("BAT") {
            continue;
        }
        let cap = std::fs::read_to_string(e.path().join("capacity")).ok()?.trim().parse().ok()?;
        let st = std::fs::read_to_string(e.path().join("status")).unwrap_or_default();
        return Some((cap, st.trim() == "Discharging"));
    }
    None
}

fn message(level: u32, cap: u32, critical: u32) -> (&'static str, String, &'static str) {
    if level <= critical {
        ("critical", format!("Bateria crítica: {cap}%"), "Ligue o carregador agora ou salve o que está fazendo.")
    } else if level <= 10 {
        ("critical", format!("Bateria muito baixa: {cap}%"), "O sistema pode desligar em poucos minutos.")
    } else {
        ("normal", format!("Bateria baixa: {cap}%"), "Procure um carregador.")
    }
}

fn pid_file() -> PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/tmp".into());
    PathBuf::from(dir).join(format!("serp-battery{}.pid", std::env::var("DISPLAY").unwrap_or_default().replace([':', '.', '/'], "_")))
}

pub fn running() -> bool {
    std::fs::read_to_string(pid_file()).ok().and_then(|t| t.trim().parse::<u32>().ok()).map(|pid| std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("battery")).unwrap_or(false)).unwrap_or(false)
}

pub fn start() {
    if running() || read().is_none() {
        return; // sem bateria (desktop): nada a vigiar
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new("setsid").arg("-f").arg(exe).args(["battery", "watch"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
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

pub fn watch() -> anyhow::Result<()> {
    if running() {
        anyhow::bail!("já está rodando");
    }
    let _ = std::fs::write(pid_file(), std::process::id().to_string());
    let mut last: Option<u32> = None;
    let mut tick = 0u32;
    let mut was_dis = read().map(|(_, d)| d);
    loop {
        // a cada 5 s: tirou/pôs o carregador? o perfil "auto" acompanha (bateria <-> estiloso)
        let dis = read().map(|(_, d)| d);
        if dis != was_dis {
            was_dis = dis;
            if let Ok(exe) = std::env::current_exe() {
                let _ = Command::new(exe).args(["mode", "sync"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
        }
        tick += 1;
        if tick % 6 != 1 {
            std::thread::sleep(Duration::from_secs(5));
            continue;
        }
        // relê as configurações a cada ciclo: ligar/desligar o aviso vale sem reiniciar
        let s = Settings::load().unwrap_or_default();
        if !s.battery.warn {
            last = None;
        } else if let Some((cap, dis)) = read() {
            let lv = levels(&s);
            let (warn, new_last) = decide(cap, dis, &lv, last);
            last = new_last;
            if let Some(level) = warn {
                let (urg, title, body) = message(level, cap, s.battery.critical);
                let _ = Command::new("notify-send").args(["-a", "Bateria", "-u", urg, "-i", if urg == "critical" { "battery-caution" } else { "battery-low" }, "-t", "0", &title, body]).stderr(Stdio::null()).status();
            }
        }
        let _ = paths::root();
        std::thread::sleep(Duration::from_secs(5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LV: [u32; 3] = [20, 10, 5];

    #[test]
    fn niveis_ordenados_e_sem_repeticao() {
        let mut s = Settings::default();
        s.battery.low = 10;
        s.battery.very_low = 20;
        s.battery.critical = 10;
        assert_eq!(levels(&s), vec![20, 10]);
        s.battery.critical = 0;
        assert_eq!(levels(&s), vec![20, 10]);
    }

    #[test]
    fn avisa_uma_vez_por_nivel_e_so_descarregando() {
        assert_eq!(decide(50, true, &LV, None), (None, None), "acima do primeiro nível: nada");
        assert_eq!(decide(20, true, &LV, None), (Some(20), Some(20)));
        assert_eq!(decide(19, true, &LV, Some(20)), (None, Some(20)), "mesmo nível: não repete");
        assert_eq!(decide(10, true, &LV, Some(20)), (Some(10), Some(10)));
        assert_eq!(decide(9, true, &LV, Some(10)), (None, Some(10)));
        assert_eq!(decide(5, true, &LV, Some(10)), (Some(5), Some(5)));
        assert_eq!(decide(3, true, &LV, Some(5)), (None, Some(5)));
    }

    #[test]
    fn pulou_niveis_avisa_o_mais_grave_e_nao_os_anteriores() {
        // ficou ligada, acordou em 8 %: avisa o nível 10 (não o 20)
        assert_eq!(decide(8, true, &LV, None), (Some(10), Some(10)));
        // acordou em 3 %: avisa o crítico
        assert_eq!(decide(3, true, &LV, None), (Some(5), Some(5)));
    }

    #[test]
    fn carregar_zera_e_a_proxima_descarga_avisa_de_novo() {
        assert_eq!(decide(8, false, &LV, Some(10)), (None, None));
        assert_eq!(decide(8, true, &LV, None), (Some(10), Some(10)));
        // recuperou acima do primeiro nível sem carregador "oficial" (leitura estranha): também zera
        assert_eq!(decide(60, true, &LV, Some(5)), (None, None));
    }

    #[test]
    fn urgencia_cresce_com_o_nivel() {
        assert_eq!(message(20, 19, 5).0, "normal");
        assert_eq!(message(10, 9, 5).0, "critical");
        assert!(message(5, 4, 5).1.contains("crítica"));
    }
}
