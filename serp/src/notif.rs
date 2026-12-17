// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Notificações e estado de "não incomodar": `serp dnd`, histórico em rofi (`serp notif history`) e `serp caffeine`.
use crate::paths;
use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};

fn dunstctl(args: &[&str]) -> Option<String> {
    let o = Command::new("dunstctl").args(args).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send").args(["-a", "serp", "-t", "2500", title, body]).stderr(Stdio::null()).status();
}

/// Pede ao eww para reler agora o estado da barra (DND/caffeine), em vez de esperar o próximo ciclo de 5 s.
pub fn refresh_bar() {
    let _ = Command::new("eww").args(["-c"]).arg(paths::root().join("eww")).args(["poll", "sys"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

// ───────────────────────── não incomodar ─────────────────────────

pub fn dnd_on() -> bool {
    dunstctl(&["is-paused"]).as_deref() == Some("true")
}

pub fn dnd_set(on: bool) -> Result<()> {
    if dunstctl(&["is-paused"]).is_none() {
        bail!("o dunst não está rodando (dunstctl não respondeu)");
    }
    // o aviso de "ligado" sai ANTES de pausar (senão ele mesmo seria engolido)
    if on {
        notify("Não incomodar", "Ligado: as notificações ficam guardadas no histórico (Super+Ctrl+N).");
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    dunstctl(&["set-paused", if on { "true" } else { "false" }]).context("dunstctl set-paused falhou")?;
    if !on {
        notify("Não incomodar", "Desligado.");
    }
    refresh_bar();
    Ok(())
}

pub fn dnd(action: &str) -> Result<()> {
    match action {
        "on" => dnd_set(true),
        "off" => dnd_set(false),
        "toggle" => dnd_set(!dnd_on()),
        "status" => {
            println!("{}", if dnd_on() { "ligado" } else { "desligado" });
            Ok(())
        }
        a => bail!("ação inválida '{a}' — use on, off, toggle ou status"),
    }
}

// ───────────────────────── histórico ─────────────────────────

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub app: String,
    pub summary: String,
    pub body: String,
}

fn text_of(v: &Value, k: &str) -> String {
    v[k]["data"].as_str().unwrap_or("").replace('\n', " ").trim().to_string()
}

/// Interpreta `dunstctl history` ({"type":"aai","data":[[{...}, ...]]}).
pub fn parse_history(json: &str) -> Vec<Entry> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return vec![] };
    v["data"][0]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| Entry { id: n["id"]["data"].as_u64().unwrap_or(0), app: text_of(n, "appname"), summary: text_of(n, "summary"), body: text_of(n, "body") })
        .collect()
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

pub fn line(e: &Entry) -> String {
    let who = if e.app.is_empty() { "—".to_string() } else { e.app.clone() };
    let body = if e.body.is_empty() { String::new() } else { format!("  ·  {}", clip(&e.body, 70)) };
    format!("{:<14} {}{}", clip(&who, 14), clip(&e.summary, 50), body)
}

pub fn history_menu() -> Result<()> {
    let theme = paths::root().join("rofi/launcher.rasi");
    loop {
        let list = parse_history(&dunstctl(&["history"]).context("o dunst não respondeu")?);
        if list.is_empty() {
            notify("Notificações", "O histórico está vazio.");
            return Ok(());
        }
        let lines: Vec<String> = list.iter().map(line).collect();
        let mesg = format!("{} · Enter mostra de novo · Alt+Del apaga · Alt+Shift+Del limpa tudo · não incomodar: {}", list.len(), if dnd_on() { "LIGADO" } else { "desligado" });
        let mut c = Command::new("rofi");
        c.args(["-dmenu", "-i", "-format", "i", "-p", "notificações", "-mesg", &mesg, "-kb-custom-1", "Alt+Delete", "-kb-custom-2", "Alt+Shift+Delete", "-theme"]).arg(&theme);
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("rofi")?;
        child.stdin.as_mut().context("stdin")?.write_all(lines.join("\n").as_bytes())?;
        drop(child.stdin.take());
        let out = child.wait_with_output()?;
        let code = out.status.code().unwrap_or(1);
        let idx: Option<usize> = String::from_utf8_lossy(&out.stdout).trim().parse().ok();
        match (code, idx) {
            (11, _) => {
                dunstctl(&["history-clear"]);
                return Ok(());
            }
            (10, Some(i)) if i < list.len() => {
                dunstctl(&["history-rm", &list[i].id.to_string()]);
            }
            (0, Some(i)) if i < list.len() => {
                dunstctl(&["history-pop", &list[i].id.to_string()]);
                return Ok(());
            }
            _ => return Ok(()),
        }
    }
}

// ───────────────────────── caffeine ─────────────────────────

fn state_file() -> std::path::PathBuf {
    paths::state_dir().join("caffeine")
}

pub fn caffeine_on() -> bool {
    let Some(pid) = std::fs::read_to_string(state_file()).ok().and_then(|t| t.lines().next().and_then(|l| l.trim().parse::<u32>().ok())) else { return false };
    std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("systemd-inhibit") || c.contains("sleep")).unwrap_or(false)
}

/// "timeout: 600    cycle: 600" (saída de `xset q`) -> (600, 600)
pub fn parse_xset_timeout(q: &str) -> Option<(u32, u32)> {
    let l = q.lines().find(|l| l.contains("timeout:"))?;
    let mut it = l.split_whitespace();
    let t = it.position(|w| w == "timeout:").and_then(|_| it.next())?.parse().ok()?;
    let c = it.position(|w| w == "cycle:").and_then(|_| it.next())?.parse().ok()?;
    Some((t, c))
}

fn xset(args: &[&str]) {
    let _ = Command::new("xset").args(args).stderr(Stdio::null()).status();
}

pub fn caffeine_set(on: bool) -> Result<()> {
    if on == caffeine_on() {
        return Ok(());
    }
    if on {
        let (t, c) = Command::new("xset").arg("q").output().ok().and_then(|o| parse_xset_timeout(&String::from_utf8_lossy(&o.stdout))).unwrap_or((600, 600));
        // sem proteção de tela/DPMS (o xss-lock deixa de disparar) e um inibidor do systemd contra ocioso e suspensão
        xset(&["s", "off", "-dpms"]);
        let child = Command::new("setsid")
            .args(["systemd-inhibit", "--what=idle:sleep", "--who=serp", "--why=caffeine", "sleep", "infinity"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("systemd-inhibit não encontrado")?;
        std::fs::create_dir_all(paths::state_dir())?;
        std::fs::write(state_file(), format!("{}\n{t} {c}\n", child.id()))?;
        notify("Caffeine", "Ligado: a tela não apaga, não bloqueia e o sistema não suspende.");
    } else {
        let txt = std::fs::read_to_string(state_file()).unwrap_or_default();
        let mut l = txt.lines();
        if let Some(pid) = l.next() {
            // o `systemd-inhibit` é o pai do `sleep infinity`: mata os dois
            let _ = Command::new("pkill").args(["-u", &crate::paths::uid(), "-P", pid]).status();
            let _ = Command::new("kill").arg(pid).status();
        }
        let (t, c) = l.next().and_then(|x| x.split_once(' ')).and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))).unwrap_or((600, 600));
        xset(&["s", &t.to_string(), &c.to_string()]);
        xset(&["s", "on", "+dpms"]);
        let _ = std::fs::remove_file(state_file());
        notify("Caffeine", "Desligado.");
    }
    refresh_bar();
    Ok(())
}

pub fn caffeine(action: &str) -> Result<()> {
    match action {
        "on" => caffeine_set(true),
        "off" => caffeine_set(false),
        "toggle" => caffeine_set(!caffeine_on()),
        "status" => {
            println!("{}", if caffeine_on() { "ligado" } else { "desligado" });
            Ok(())
        }
        a => bail!("ação inválida '{a}' — use on, off, toggle ou status"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historico_do_dunst() {
        let j = r#"{"type":"aai","data":[[
          {"body":{"type":"s","data":"linha 1\nlinha 2"},"appname":{"type":"s","data":"Telegram"},"summary":{"type":"s","data":"Ana"},"id":{"type":"i","data":42}},
          {"body":{"type":"s","data":""},"appname":{"type":"s","data":""},"summary":{"type":"s","data":"Sem app"},"id":{"type":"i","data":7}}]]}"#;
        let h = parse_history(j);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0], Entry { id: 42, app: "Telegram".into(), summary: "Ana".into(), body: "linha 1 linha 2".into() });
        assert!(line(&h[0]).starts_with("Telegram") && line(&h[0]).contains("linha 1 linha 2"));
        assert!(line(&h[1]).starts_with('—'));
        assert!(parse_history("lixo").is_empty());
    }

    #[test]
    fn timeout_do_xset() {
        assert_eq!(parse_xset_timeout("Screen Saver:\n  prefer blanking:  yes\n  timeout:  300    cycle:  300\n"), Some((300, 300)));
        assert_eq!(parse_xset_timeout("nada"), None);
    }

    #[test]
    fn texto_longo_e_cortado_com_reticencias() {
        assert_eq!(clip("abcdef", 4), "abc…");
        assert_eq!(clip("abc", 4), "abc");
    }
}
