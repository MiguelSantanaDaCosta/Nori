// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Troca de workspace com direção (estilo Hyprland): marca as janelas com `_PICOM_SLIDE`
//! (1 = avançando, 2 = voltando) antes de trocar, para o picom animar na direção certa (ver motion.rs).
use crate::config::Settings;
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub enum Target {
    /// N-ésimo workspace (1-10)
    Goto(u32),
    Next,
    Prev,
}

fn bspc(args: &[&str]) -> Result<String> {
    let out = Command::new("bspc").args(args).output().context("bspc não encontrado")?;
    if !out.status.success() {
        bail!("bspc {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn lines(s: &str) -> Vec<String> {
    s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
}

/// 1 se o destino vem depois do atual na ordem dos workspaces, 2 se vem antes.
pub fn direction(order: &[String], cur: &str, target: &str) -> Option<u8> {
    let (a, b) = (order.iter().position(|d| d == cur)?, order.iter().position(|d| d == target)?);
    match a.cmp(&b) {
        std::cmp::Ordering::Less => Some(1),
        std::cmp::Ordering::Greater => Some(2),
        std::cmp::Ordering::Equal => None,
    }
}

/// Arquivo com as janelas ainda marcadas (1ª linha = id da troca mais recente).
fn pending_file() -> PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/tmp".into());
    let disp = std::env::var("DISPLAY").unwrap_or_default().replace([':', '.', '/'], "_");
    PathBuf::from(dir).join(format!("serp-ws-pending{disp}"))
}

/// Junta as janelas ainda marcadas por trocas anteriores com as novas, sem repetir.
pub fn merge_pending(old: &str, new: &[String]) -> Vec<String> {
    let mut v: Vec<String> = old.lines().skip(1).map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
    for w in new {
        if !v.contains(w) {
            v.push(w.clone());
        }
    }
    v
}

/// Marca em paralelo (um xprop por janela) para não atrasar a troca.
fn mark(wins: &[String], dir: u8) {
    let d = dir.to_string();
    let kids: Vec<_> = wins
        .iter()
        .filter_map(|w| Command::new("xprop").args(["-id", w, "-f", "_PICOM_SLIDE", "32c", "-set", "_PICOM_SLIDE", &d]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok())
        .collect();
    for mut k in kids {
        let _ = k.wait();
    }
}

/// Tira já as marcas que uma troca anterior deixou (a limpeza dela só roda depois da animação). Sem isto, uma troca
/// feita SEM tag herdaria a direção da anterior e deslizaria ao contrário. Devolve se havia algo a limpar.
fn clear_stale() -> bool {
    let f = pending_file();
    let Ok(txt) = std::fs::read_to_string(&f) else { return false };
    let ws: Vec<&str> = txt.lines().skip(1).map(str::trim).filter(|l| !l.is_empty()).collect();
    let kids: Vec<_> = ws.iter().filter_map(|w| Command::new("xprop").args(["-id", w, "-remove", "_PICOM_SLIDE"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()).collect();
    let any = !kids.is_empty();
    for mut k in kids {
        let _ = k.wait();
    }
    any
}

/// Tira a marca depois da animação (senão janelas abertas depois também deslizariam).
/// Só a troca mais recente limpa — e limpa tudo —, então trocas rápidas em sequência não cortam o deslize.
fn schedule_cleanup(s: &Settings, marked: &[String]) {
    let f = pending_file();
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0).to_string();
    let all = merge_pending(&std::fs::read_to_string(&f).unwrap_or_default(), marked);
    let _ = std::fs::write(&f, format!("{nonce}\n{}\n", all.join("\n")));
    let wait = crate::motion::secs(s.motion.workspace_ms, s.motion.speed) + 0.3;
    let own = marked.join(" ");
    let script = format!(
        "sleep {wait:.2}; f='{}'; \
         if [ ! -f \"$f\" ]; then ws='{own}'; \
         elif [ \"$(head -n1 \"$f\")\" = '{nonce}' ]; then ws=$(tail -n +2 \"$f\"); rm -f \"$f\"; \
         else exit 0; fi; \
         for w in $ws; do xprop -id \"$w\" -remove _PICOM_SLIDE 2>/dev/null; done; pkill -u $(id -u) -CONT -x mpv 2>/dev/null",
        f.display()
    );
    let _ = Command::new("setsid").args(["-f", "sh", "-c", &script]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

fn runtime_dir() -> PathBuf {
    PathBuf::from(std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/tmp".into()))
}

fn display_tag() -> String {
    std::env::var("DISPLAY").unwrap_or_default().replace([':', '.', '/'], "_")
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Planejamento de uma troca: (espera em ms, se anima). A espera é SEMPRE honrada: um deslize que começa com o anterior
/// ainda rodando é REBASEADO pelo picom em vez de recomeçar, e a troca no meio dele embaralha as duas animações. Se a
/// fila já passou de `max_wait` (tecla repetida, rajada de gestos), a troca é feita sem animação, logo depois do deslize
/// em curso, para o desktop não ficar "escorregando" por segundos depois que você soltou a tecla.
pub fn plan_wait(fired_ms: u128, now: u128, invoked: u128, gap_ms: u128, max_wait_ms: u128) -> (u128, bool) {
    let wait = (fired_ms + gap_ms).saturating_sub(now);
    let queued = now.saturating_sub(invoked);
    (wait, queued + wait <= max_wait_ms)
}

/// Intervalo mínimo entre duas trocas vindas da roda do mouse.
pub const WHEEL_GAP_MS: u128 = 140;

#[derive(Default, Clone, Copy)]
pub struct Opts {
    pub move_win: bool,
    pub drop_late: bool,
}

pub fn run(t: Target, o: Opts) -> Result<()> {
    let invoked = now_ms();
    let s = Settings::load().unwrap_or_default();
    // o deslize é do picom v13; o fork picom-ftlabs só anima "tags" (awesome/dwm/herb), então aqui é troca direta
    let animate = s.appearance.animations && s.motion.workspace && crate::picomx::detect() == crate::picomx::Flavor::Stock;
    // roda do mouse (e touchpad, que manda dezenas de eventos por segundo): no máximo uma troca a cada 140 ms
    if o.drop_late {
        let f = runtime_dir().join(format!("serp-ws{}.wheel", display_tag()));
        let last: u128 = std::fs::read_to_string(&f).ok().and_then(|x| x.trim().parse().ok()).unwrap_or(0);
        if invoked.saturating_sub(last) < WHEEL_GAP_MS {
            return Ok(());
        }
        let _ = std::fs::write(&f, invoked.to_string());
    }
    // uma troca por vez: as seguintes ficam na fila, em ordem (a trava é liberada ao sair)
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(runtime_dir().join(format!("serp-ws{}.lock", display_tag()))).ok();
    if let Some(l) = &lock {
        let _ = l.lock();
    }
    let fired_f = runtime_dir().join(format!("serp-ws{}.fired", display_tag()));
    let gap = if s.motion.workspace_gap_ms > 0 { s.motion.workspace_gap_ms as u128 } else { (crate::motion::secs(s.motion.workspace_ms, s.motion.speed) * 1000.0) as u128 + 60 };
    let (wait, fits) = plan_wait(std::fs::read_to_string(&fired_f).ok().and_then(|x| x.trim().parse().ok()).unwrap_or(0), now_ms(), invoked, gap, 500);
    if std::env::var_os("SERP_WS_DEBUG").is_some() {
        eprintln!("ws[{}]: fila={}ms espera={}ms anima={} intervalo={}ms", std::process::id(), now_ms().saturating_sub(invoked), wait, fits, gap);
    }
    // roda do mouse girada rápido: o que não cabe na fila é descartado, senão o desktop "escorrega" pelos 10 workspaces
    if o.drop_late && !fits {
        return Ok(());
    }
    // espera o deslize anterior terminar (mesmo sem animar, para não trocar no meio dele)
    if wait > 0 && animate {
        std::thread::sleep(std::time::Duration::from_millis(wait as u64));
    }
    let animate = animate && fits;
    // tudo abaixo roda DEPOIS da espera: "próximo" parte de onde a tela realmente está
    let selector = match t {
        Target::Goto(n) => format!("^{n}"),
        Target::Next => "next.local".to_string(),
        Target::Prev => "prev.local".to_string(),
    };
    let target = bspc(&["query", "-D", "-d", &selector])?;
    let cur = bspc(&["query", "-D", "-d", "focused"])?;
    if target.is_empty() || target == cur {
        return Ok(());
    }
    let mut marked: Vec<String> = vec![];
    if animate {
        // em outro monitor nada sai da tela: só desliza quando os dois estão no MESMO monitor
        let mon = |d: &str| bspc(&["query", "-M", "-d", d]).unwrap_or_default();
        let m = mon(&cur);
        if !m.is_empty() && m == mon(&target) {
            let order = lines(&bspc(&["query", "-D", "-m", &m]).unwrap_or_default());
            if let Some(dir) = direction(&order, &cur, &target) {
                for d in [&cur, &target] {
                    // ocultas não aparecem; sticky ficam paradas na tela (como no Hyprland "pin")
                    marked.extend(lines(&bspc(&["query", "-N", "-d", d, "-n", ".window.!hidden.!sticky"]).unwrap_or_default()));
                }
                if crate::vidwall::running() {
                    crate::vidwall::freeze_for(crate::motion::secs(s.motion.workspace_ms, s.motion.speed) as f64 + 0.5);
                }
                mark(&marked, dir);
                // O X entrega a marca ao picom ANTES do unmap, mas o picom só reavalia as regras depois, e pode tratar o
                // unmap ainda com a regra velha (sem deslize, ou deslizando ao contrário). Não há como perguntar se ele já
                // reavaliou; a margem é de tempo (4 quadros a 60 Hz = 60 ms), medida no repositório picom-conf.
                if !marked.is_empty() {
                    std::thread::sleep(std::time::Duration::from_millis(s.motion.workspace_settle_ms.min(300) as u64));
                }
            }
        }
    }
    if marked.is_empty() && clear_stale() {
        std::thread::sleep(std::time::Duration::from_millis(s.motion.workspace_settle_ms.min(300) as u64));
    }
    let mut moved: Option<String> = None;
    if o.move_win {
        // a janela em foco vai para o destino e você a acompanha (sem janela em foco, só troca de workspace)
        let id = bspc(&["query", "-N", "-n", "focused.local"]).unwrap_or_default();
        if !id.is_empty() {
            if marked.is_empty() {
                // sem deslize: movimento atômico do bspwm, a janela continua em foco
                return bspc(&["node", &id, "-d", &target, "--follow"]).map(|_| ());
            }
            bspc(&["node", &id, "-d", &target])?;
            moved = Some(id);
        }
    }
    if s.overview.thumbnails {
        crate::overview::cache_current(); // miniaturas das janelas que vão ser escondidas
    }
    bspc(&["desktop", "-f", &target])?;
    if let Some(id) = moved {
        let _ = bspc(&["node", &id, "-f"]);
    }
    if !marked.is_empty() {
        let _ = std::fs::write(&fired_f, now_ms().to_string());
        schedule_cleanup(&s, &marked);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcao_pela_ordem_dos_workspaces() {
        let order: Vec<String> = ["a", "b", "c", "d"].iter().map(|s| s.to_string()).collect();
        assert_eq!(direction(&order, "a", "c"), Some(1));
        assert_eq!(direction(&order, "d", "b"), Some(2));
        assert_eq!(direction(&order, "b", "b"), None);
        assert_eq!(direction(&order, "x", "b"), None);
    }

    #[test]
    fn pacing_espera_o_deslize_anterior_e_deixa_de_animar_se_a_fila_passar_de_500ms() {
        // último deslize há 100 ms, intervalo de 280: faltam 180 ms, e anima
        assert_eq!(plan_wait(1000, 1100, 1100, 280, 500), (180, true));
        // já passou do intervalo: sem espera
        assert_eq!(plan_wait(1000, 1500, 1500, 280, 500), (0, true));
        // ficou 400 ms na fila e ainda faltam 180: passa de 500 → espera o deslize terminar, mas troca sem animar
        assert_eq!(plan_wait(1000, 1100, 700, 280, 500), (180, false));
        // nunca deslizou antes
        assert_eq!(plan_wait(0, 5000, 5000, 280, 500), (0, true));
    }

    #[test]
    fn pendentes_juntam_sem_repetir_e_ignoram_o_id() {
        let new: Vec<String> = ["0x2", "0x3"].iter().map(|s| s.to_string()).collect();
        assert_eq!(merge_pending("123\n0x1\n0x2\n", &new), vec!["0x1", "0x2", "0x3"]);
        assert_eq!(merge_pending("", &new), vec!["0x2", "0x3"]);
    }
}
