//! Troca de workspace com direção: marca as janelas com `_PICOM_SLIDE` (1 = avançando, 2 = voltando)
//! antes de trocar, para o picom animar o deslize na direção certa (ver motion.rs).
use crate::config::Settings;
use anyhow::{Context, Result, bail};
use std::process::{Command, Stdio};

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

pub fn run(t: Target) -> Result<()> {
    let s = Settings::load().unwrap_or_default();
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
    let animate = s.appearance.animations && s.motion.workspace;
    let order = lines(&bspc(&["query", "-D"])?);
    let mut marked: Vec<String> = vec![];
    if animate {
        if let Some(dir) = direction(&order, &cur, &target) {
            for d in [&cur, &target] {
                marked.extend(lines(&bspc(&["query", "-N", "-d", d, "-n", ".window"]).unwrap_or_default()));
            }
            // marca em paralelo (um xprop por janela) para não atrasar a troca
            let kids: Vec<_> = marked
                .iter()
                .filter_map(|w| Command::new("xprop").args(["-id", w, "-f", "_PICOM_SLIDE", "32c", "-set", "_PICOM_SLIDE", &dir.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok())
                .collect();
            for mut k in kids {
                let _ = k.wait();
            }
        }
    }
    bspc(&["desktop", "-f", &target])?;
    if !marked.is_empty() {
        // limpa a marca depois da animação, para janelas abertas depois não deslizarem
        let wait = crate::motion::secs(s.motion.workspace_ms, s.motion.speed) + 0.3;
        let cmds: String = marked.iter().map(|w| format!("xprop -id {w} -remove _PICOM_SLIDE;")).collect();
        let _ = Command::new("setsid").args(["-f", "sh", "-c", &format!("sleep {wait:.2}; {cmds}")]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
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
}
