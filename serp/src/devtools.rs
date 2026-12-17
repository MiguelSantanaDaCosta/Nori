// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Ferramentas para programadores: estado do git do terminal em foco, containers, portas abertas,
//! VPN/proxy, discos removíveis e monitor de recursos. Cada uma tem (1) um resumo para a barra
//! (`serp dev bar`, JSON) e (2) um menu em rofi (`serp dev menu <tipo>`).
use crate::{config::Settings, paths};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

// ───────────────────────── utilidades ─────────────────────────

/// Roda um comando com limite de 3 s (daemons parados não travam a barra).
fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new("timeout").arg("3").arg(cmd).args(args).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).to_string())
}

fn has(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send").args(["-a", "serp", title, body]).stderr(Stdio::null()).status();
}

pub fn human_bytes(b: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else { format!("{v:.1} {}", U[i]) }
}

/// Menu em rofi. Devolve (código de saída, índice escolhido). `kb` = atalhos customizados (-kb-custom-N).
fn menu(lines: &[String], prompt: &str, mesg: &str, kb: &[&str], active_row: Option<usize>) -> Option<(i32, usize)> {
    let theme = paths::root().join("rofi/launcher.rasi");
    let mut c = Command::new("rofi");
    c.args(["-dmenu", "-i", "-format", "i", "-p", prompt, "-mesg", mesg, "-theme"]).arg(&theme);
    c.args(["-theme-str", "mode-switcher { enabled: false; }"]);
    for (i, k) in kb.iter().enumerate() {
        c.arg(format!("-kb-custom-{}", i + 1)).arg(k);
    }
    if let Some(a) = active_row {
        c.args(["-a", &a.to_string()]);
    }
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.as_mut()?.write_all(lines.join("\n").as_bytes()).ok()?;
    drop(child.stdin.take());
    let out = child.wait_with_output().ok()?;
    let code = out.status.code().unwrap_or(1);
    if code == 1 {
        return None; // Esc
    }
    let idx: usize = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some((code, idx))
}

// ───────────────────────── git ─────────────────────────

#[derive(Debug, Default, PartialEq)]
pub struct Git {
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    pub staged: u32,
    pub modified: u32,
    pub untracked: u32,
    pub conflicts: u32,
}

impl Git {
    pub fn dirty(&self) -> bool {
        self.staged + self.modified + self.untracked + self.conflicts > 0
    }
    pub fn text(&self) -> String {
        let mut t = self.branch.clone();
        if self.staged > 0 {
            t += &format!(" ●{}", self.staged);
        }
        if self.modified > 0 {
            t += &format!(" ✚{}", self.modified);
        }
        if self.untracked > 0 {
            t += &format!(" ?{}", self.untracked);
        }
        if self.conflicts > 0 {
            t += &format!(" ✖{}", self.conflicts);
        }
        if self.ahead > 0 {
            t += &format!(" ↑{}", self.ahead);
        }
        if self.behind > 0 {
            t += &format!(" ↓{}", self.behind);
        }
        t
    }
}

/// Interpreta `git status --porcelain=v2 --branch`.
pub fn parse_git(out: &str) -> Option<Git> {
    let mut g = Git::default();
    let mut seen = false;
    for l in out.lines() {
        if let Some(h) = l.strip_prefix("# branch.head ") {
            g.branch = if h == "(detached)" { "detached".into() } else { h.to_string() };
            seen = true;
        } else if let Some(ab) = l.strip_prefix("# branch.ab ") {
            let mut it = ab.split_whitespace();
            g.ahead = it.next().and_then(|a| a.trim_start_matches('+').parse().ok()).unwrap_or(0);
            g.behind = it.next().and_then(|b| b.trim_start_matches('-').parse().ok()).unwrap_or(0);
        } else if l.starts_with("1 ") || l.starts_with("2 ") {
            let xy: Vec<char> = l.split_whitespace().nth(1).unwrap_or("..").chars().collect();
            if xy.first().is_some_and(|c| *c != '.') {
                g.staged += 1;
            }
            if xy.get(1).is_some_and(|c| *c != '.') {
                g.modified += 1;
            }
        } else if l.starts_with("u ") {
            g.conflicts += 1;
        } else if l.starts_with("? ") {
            g.untracked += 1;
        }
    }
    seen.then_some(g)
}

pub struct P {
    pub pid: u32,
    pub ppid: u32,
    pub start: u64,
}

/// Dentre os descendentes de `root` (o terminal), o processo-folha mais novo: é o shell/comando
/// em primeiro plano. Sem descendentes, o próprio terminal.
pub fn pick_leaf(procs: &[P], root: u32) -> u32 {
    let mut desc = vec![];
    let mut frontier = vec![root];
    while let Some(p) = frontier.pop() {
        for c in procs.iter().filter(|c| c.ppid == p) {
            desc.push(c);
            frontier.push(c.pid);
        }
    }
    desc.iter().filter(|c| !procs.iter().any(|k| k.ppid == c.pid)).max_by_key(|c| c.start).map(|c| c.pid).unwrap_or(root)
}

fn all_ps() -> Vec<P> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
            let Ok(st) = std::fs::read_to_string(e.path().join("stat")) else { continue };
            let Some(b) = st.rfind(')') else { continue };
            let f: Vec<&str> = st[b + 2..].split_whitespace().collect();
            let (Some(pp), Some(s)) = (f.get(1).and_then(|x| x.parse().ok()), f.get(19).and_then(|x| x.parse().ok())) else { continue };
            v.push(P { pid, ppid: pp, start: s });
        }
    }
    v
}

/// Diretório de trabalho do terminal em foco.
pub fn focused_cwd() -> Option<String> {
    let id = run("bspc", &["query", "-N", "-n", "focused"])?.trim().to_string();
    let prop = run("xprop", &["-id", &id, "_NET_WM_PID"])?;
    let pid: u32 = prop.split('=').nth(1)?.trim().parse().ok()?;
    let leaf = pick_leaf(&all_ps(), pid);
    std::fs::read_link(format!("/proc/{leaf}/cwd")).ok().map(|p| p.to_string_lossy().to_string())
}

pub fn git_for_focus() -> Option<Git> {
    let cwd = focused_cwd()?;
    parse_git(&run("git", &["--no-optional-locks", "-C", &cwd, "status", "--porcelain=v2", "--branch"])?)
}

// ───────────────────────── containers ─────────────────────────

#[derive(Debug, PartialEq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub running: bool,
}

pub fn engine(s: &Settings) -> Option<&'static str> {
    match s.dev.engine.as_str() {
        "docker" => has("docker").then_some("docker"),
        "podman" => has("podman").then_some("podman"),
        _ => ["docker", "podman"].into_iter().find(|e| has(e)),
    }
}

pub fn parse_containers(out: &str) -> Vec<Container> {
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 4).then(|| Container {
                id: f[0].into(),
                name: f[1].into(),
                image: f[2].into(),
                status: f[3].into(),
                running: f[3].starts_with("Up"),
            })
        })
        .collect()
}

/// O dockerd está rodando? Olha só os processos: perguntar ao `docker` ativaria o serviço sozinho quando o `docker.socket`
/// está habilitado (socket activation), e a barra nunca deve ligar nada.
pub fn docker_daemon_running() -> bool {
    std::fs::read_dir("/proc").into_iter().flatten().flatten().any(|e| {
        let n = e.file_name();
        n.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) && std::fs::read_to_string(e.path().join("comm")).map(|c| matches!(c.trim(), "dockerd" | "rootlesskit")).unwrap_or(false)
    })
}

pub fn containers(e: &str) -> Option<Vec<Container>> {
    // docker parado = nenhum container; nada de chamar o docker (e acordar o serviço)
    if e == "docker" && !docker_daemon_running() {
        return Some(vec![]);
    }
    run(e, &["ps", "-a", "--format", "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.Status}}"]).map(|o| parse_containers(&o))
}

// ───────────────────────── portas ─────────────────────────

#[derive(Debug, PartialEq, Clone)]
pub struct Port {
    pub port: u16,
    pub addr: String,
    pub pid: u32,
    pub name: String,
}

/// Interpreta `ss -ltnpH` (só vê os processos do próprio usuário, sem root).
pub fn parse_ports(out: &str) -> Vec<Port> {
    let mut v: Vec<Port> = vec![];
    for l in out.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        let Some(local) = f.get(3) else { continue };
        let Some((addr, port)) = local.rsplit_once(':') else { continue };
        let Ok(port) = port.parse::<u16>() else { continue };
        let users = f.iter().find(|x| x.starts_with("users:")).copied().unwrap_or("");
        let name = users.split('"').nth(1).unwrap_or("?").to_string();
        let pid = users.split("pid=").nth(1).and_then(|p| p.split(|c: char| !c.is_ascii_digit()).next()).and_then(|p| p.parse().ok()).unwrap_or(0);
        if !v.iter().any(|p| p.port == port && p.pid == pid) {
            v.push(Port { port, addr: addr.trim_matches(['[', ']']).to_string(), pid, name });
        }
    }
    v.sort_by_key(|p| p.port);
    v
}

pub fn ports() -> Vec<Port> {
    run("ss", &["-ltnpH"]).map(|o| parse_ports(&o)).unwrap_or_default().into_iter().filter(|p| p.pid != 0).collect()
}

// ───────────────────────── VPN / proxy ─────────────────────────

/// `nmcli -t` separa campos por ':' e escapa ':' dentro do valor com '\'.
pub fn split_nm(line: &str) -> Vec<String> {
    let (mut out, mut cur, mut esc) = (vec![], String::new(), false);
    for c in line.chars() {
        match (esc, c) {
            (true, c) => {
                cur.push(c);
                esc = false;
            }
            (false, '\\') => esc = true,
            (false, ':') => out.push(std::mem::take(&mut cur)),
            (false, c) => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// (nome, ativa) das conexões VPN/WireGuard.
pub fn vpns() -> Vec<(String, bool)> {
    let all = run("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show"]).unwrap_or_default();
    let act = run("nmcli", &["-t", "-f", "NAME", "connection", "show", "--active"]).unwrap_or_default();
    let active: Vec<String> = act.lines().map(|l| split_nm(l).remove(0)).collect();
    all.lines()
        .map(split_nm)
        .filter(|f| f.len() >= 2 && matches!(f[1].as_str(), "vpn" | "wireguard"))
        .map(|f| (f[0].clone(), active.contains(&f[0])))
        .collect()
}

pub fn proxy_on() -> bool {
    run("gsettings", &["get", "org.gnome.system.proxy", "mode"]).is_some_and(|o| o.contains("manual"))
}

pub fn set_proxy(s: &Settings, on: bool) {
    let (h, p) = (s.dev.proxy_host.as_str(), s.dev.proxy_port.to_string());
    if on {
        for sch in ["http", "https"] {
            let k = format!("org.gnome.system.proxy.{sch}");
            let _ = Command::new("gsettings").args(["set", &k, "host", h]).status();
            let _ = Command::new("gsettings").args(["set", &k, "port", &p]).status();
        }
    }
    let _ = Command::new("gsettings").args(["set", "org.gnome.system.proxy", "mode", if on { "manual" } else { "none" }]).status();
}

// ───────────────────────── discos ─────────────────────────

#[derive(Debug, PartialEq, Clone)]
pub struct Disk {
    pub path: String,
    pub parent: String,
    pub label: String,
    pub size: String,
    pub fstype: String,
    pub mount: Option<String>,
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => s == "1" || s == "true",
        Value::Number(n) => n.as_i64() == Some(1),
        _ => false,
    }
}

/// Partições com sistema de arquivos em dispositivos removíveis (USB, SD) a partir de `lsblk -J`.
pub fn parse_disks(json_text: &str) -> Vec<Disk> {
    let Ok(v) = serde_json::from_str::<Value>(json_text) else { return vec![] };
    let mut out = vec![];
    fn walk(n: &Value, parent: &str, removable: bool, out: &mut Vec<Disk>) {
        let path = n["path"].as_str().unwrap_or("").to_string();
        let rem = removable || truthy(&n["hotplug"]) || truthy(&n["rm"]);
        let kids = n["children"].as_array();
        let fstype = n["fstype"].as_str().unwrap_or("");
        if rem && !fstype.is_empty() && !matches!(fstype, "crypto_LUKS" | "swap") && kids.is_none() {
            out.push(Disk {
                path: path.clone(),
                parent: parent.to_string(),
                label: n["label"].as_str().unwrap_or("").to_string(),
                size: n["size"].as_str().unwrap_or("").to_string(),
                fstype: fstype.to_string(),
                mount: n["mountpoint"].as_str().map(String::from),
            });
        }
        if let Some(k) = kids {
            let par = if n["type"] == "disk" { path.as_str() } else { parent };
            for c in k {
                walk(c, par, rem, out);
            }
        }
    }
    for d in v["blockdevices"].as_array().into_iter().flatten() {
        walk(d, "", false, &mut out);
    }
    out
}

pub fn disks() -> Vec<Disk> {
    run("lsblk", &["-J", "-o", "NAME,PATH,LABEL,SIZE,TYPE,MOUNTPOINT,RM,HOTPLUG,FSTYPE"]).map(|o| parse_disks(&o)).unwrap_or_default()
}

// ───────────────────────── recursos ─────────────────────────

/// (ocupado, total) da primeira linha de /proc/stat.
pub fn parse_cpu(stat: &str) -> Option<(u64, u64)> {
    let f: Vec<u64> = stat.lines().next()?.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if f.len() < 5 {
        return None;
    }
    let idle = f[3] + f.get(4).copied().unwrap_or(0);
    let total: u64 = f.iter().take(8).sum();
    Some((total - idle, total))
}

pub fn cpu_percent(a: (u64, u64), b: (u64, u64)) -> f64 {
    let dt = b.1.saturating_sub(a.1);
    if dt == 0 { 0.0 } else { b.0.saturating_sub(a.0) as f64 / dt as f64 * 100.0 }
}

fn meminfo() -> HashMap<String, u64> {
    std::fs::read_to_string("/proc/meminfo")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.to_string(), v.split_whitespace().next()?.parse::<u64>().ok()? * 1024))
        })
        .collect()
}

fn net_bytes() -> (u64, u64) {
    let t = std::fs::read_to_string("/proc/net/dev").unwrap_or_default();
    t.lines().skip(2).filter_map(|l| l.split_once(':')).filter(|(n, _)| n.trim() != "lo").fold((0, 0), |(rx, tx), (_, v)| {
        let f: Vec<u64> = v.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (rx + f.first().copied().unwrap_or(0), tx + f.get(8).copied().unwrap_or(0))
    })
}

struct Pr {
    pid: u32,
    name: String,
    ticks: u64,
    rss: u64,
}

fn read_all() -> Vec<Pr> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
            let Ok(st) = std::fs::read_to_string(e.path().join("stat")) else { continue };
            let (Some(a), Some(b)) = (st.find('('), st.rfind(')')) else { continue };
            let f: Vec<&str> = st[b + 2..].split_whitespace().collect();
            let t = |i: usize| f.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
            v.push(Pr { pid, name: st[a + 1..b].to_string(), ticks: t(11) + t(12), rss: t(21) * 4096 });
        }
    }
    v
}

pub struct Snapshot {
    pub cpu: f64,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    pub rx_s: u64,
    pub tx_s: u64,
    pub temp: Option<f64>,
    pub load: String,
    /// (pid, nome, cpu %, ram)
    pub procs: Vec<(u32, String, f64, u64)>,
}

pub fn snapshot() -> Snapshot {
    let ms = 450u64;
    let c0 = parse_cpu(&std::fs::read_to_string("/proc/stat").unwrap_or_default()).unwrap_or((0, 1));
    let n0 = net_bytes();
    let p0 = read_all();
    std::thread::sleep(Duration::from_millis(ms));
    let c1 = parse_cpu(&std::fs::read_to_string("/proc/stat").unwrap_or_default()).unwrap_or((0, 1));
    let n1 = net_bytes();
    let p1 = read_all();
    let m = meminfo();
    let g = |k: &str| m.get(k).copied().unwrap_or(0);
    let df = run("df", &["-B1", "--output=used,size", "/"]).unwrap_or_default();
    let dv: Vec<u64> = df.lines().nth(1).unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    let temp = std::fs::read_dir("/sys/class/thermal")
        .ok()
        .map(|rd| rd.flatten().filter_map(|e| std::fs::read_to_string(e.path().join("temp")).ok()?.trim().parse::<f64>().ok()).fold(0.0, f64::max))
        .filter(|t| *t > 0.0)
        .map(|t| t / 1000.0);
    let secs = ms as f64 / 1000.0;
    let mut procs: Vec<(u32, String, f64, u64)> = p1
        .iter()
        .map(|p| {
            let before = p0.iter().find(|q| q.pid == p.pid).map(|q| q.ticks).unwrap_or(p.ticks);
            (p.pid, p.name.clone(), p.ticks.saturating_sub(before) as f64 / 100.0 / secs * 100.0, p.rss)
        })
        .collect();
    procs.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap().then(b.3.cmp(&a.3)));
    Snapshot {
        cpu: cpu_percent(c0, c1),
        mem_used: g("MemTotal").saturating_sub(g("MemAvailable")),
        mem_total: g("MemTotal"),
        swap_used: g("SwapTotal").saturating_sub(g("SwapFree")),
        disk_used: dv.first().copied().unwrap_or(0),
        disk_total: dv.get(1).copied().unwrap_or(0),
        rx_s: ((n1.0.saturating_sub(n0.0)) as f64 / secs) as u64,
        tx_s: ((n1.1.saturating_sub(n0.1)) as f64 / secs) as u64,
        temp,
        load: std::fs::read_to_string("/proc/loadavg").unwrap_or_default().split_whitespace().take(3).collect::<Vec<_>>().join(" "),
        procs,
    }
}

fn bar_gauge(pct: f64, w: usize) -> String {
    let n = ((pct / 100.0) * w as f64).round().clamp(0.0, w as f64) as usize;
    format!("{}{}", "█".repeat(n), "░".repeat(w - n))
}

// ───────────────────────── resumo da barra ─────────────────────────

/// JSON consumido pelo eww. Só calcula o que está ligado em `bar.modules`.
pub fn bar_json(s: &Settings) -> Value {
    let m = &s.bar.modules;
    let mut j = json!({"git_on": false, "git": "", "git_dirty": false, "ct_on": false, "ct": 0, "ct_tip": "",
        "ports": 0, "ports_tip": "", "vpn_on": false, "proxy_on": false, "net_tip": "", "disks": 0, "disks_tip": ""});
    if m.git {
        if let Some(g) = git_for_focus() {
            j["git_on"] = json!(true);
            j["git"] = json!(g.text());
            j["git_dirty"] = json!(g.dirty());
        }
    }
    if m.containers {
        if let Some(cs) = engine(s).and_then(containers) {
            let up: Vec<&Container> = cs.iter().filter(|c| c.running).collect();
            j["ct_on"] = json!(!up.is_empty());
            j["ct"] = json!(up.len());
            j["ct_tip"] = json!(format!("{} rodando de {}: {}", up.len(), cs.len(), up.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", ")));
        }
    }
    if m.ports {
        let p = ports();
        j["ports"] = json!(p.len());
        j["ports_tip"] = json!(p.iter().map(|x| format!("{} {}", x.port, x.name)).collect::<Vec<_>>().join("\n"));
    }
    if m.vpn {
        let v = vpns();
        let on = v.iter().any(|x| x.1);
        let px = proxy_on();
        j["vpn_on"] = json!(on);
        j["proxy_on"] = json!(px);
        j["net_tip"] = json!(format!("VPN: {} · proxy: {}", if on { v.iter().filter(|x| x.1).map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ") } else { "desligada".into() }, if px { "ligado" } else { "desligado" }));
    }
    if m.disks {
        let d = disks();
        j["disks"] = json!(d.len());
        j["disks_tip"] = json!(d.iter().map(|x| format!("{} {}{}", if x.label.is_empty() { &x.path } else { &x.label }, x.size, if x.mount.is_some() { " (montado)" } else { "" })).collect::<Vec<_>>().join("\n"));
    }
    j
}

// ───────────────────────── menus ─────────────────────────

pub fn open_menu(kind: &str) -> Result<()> {
    let s = Settings::load()?;
    match kind {
        "git" => menu_git(&s),
        "containers" => menu_containers(&s),
        "ports" => menu_ports(),
        "vpn" => menu_vpn(&s),
        "disks" => menu_disks(&s),
        "resources" => menu_resources(),
        _ => anyhow::bail!("menu desconhecido '{kind}' — use: git, containers, ports, vpn, disks, resources"),
    }
}

fn menu_git(s: &Settings) -> Result<()> {
    let cwd = focused_cwd().context("não foi possível descobrir o diretório do terminal em foco")?;
    let out = run("git", &["--no-optional-locks", "-C", &cwd, "status", "--short", "--branch"]).context("não é um repositório git")?;
    let lines: Vec<String> = out.lines().map(String::from).collect();
    if menu(&lines, "git", &format!("{cwd}  ·  Enter abre um terminal aqui"), &[], None).is_some() {
        let _ = Command::new(&s.terminal.command).current_dir(&cwd).spawn();
    }
    Ok(())
}

fn menu_containers(s: &Settings) -> Result<()> {
    let e = engine(s).context("nem docker nem podman encontrados")?;
    loop {
        let Some(cs) = containers(e) else {
            notify("Containers", &format!("{e} não respondeu (o serviço está rodando?)"));
            return Ok(());
        };
        if cs.is_empty() {
            notify("Containers", "Nenhum container.");
            return Ok(());
        }
        let lines: Vec<String> = cs.iter().map(|c| format!("{}  {:<22} {:<28} {}", if c.running { "●" } else { "○" }, c.name, c.image, c.status)).collect();
        let mesg = format!("{e} · Enter inicia/para · Alt+R reinicia · Alt+L logs · Alt+D remove (parado)");
        let Some((code, i)) = menu(&lines, "containers", &mesg, &["Alt+r", "Alt+l", "Alt+d"], None) else { return Ok(()) };
        let c = &cs[i];
        match code {
            10 => drop(Command::new(e).args(["restart", &c.id]).output()),
            11 => {
                let _ = Command::new(&s.terminal.command).args(["-e", e, "logs", "-f", "--tail", "200", &c.id]).spawn();
                return Ok(());
            }
            12 if !c.running => drop(Command::new(e).args(["rm", &c.id]).output()),
            12 => notify("Containers", "Pare o container antes de remover."),
            _ => drop(Command::new(e).args([if c.running { "stop" } else { "start" }, &c.id]).output()),
        }
    }
}

fn menu_ports() -> Result<()> {
    loop {
        let ps = ports();
        if ps.is_empty() {
            notify("Portas", "Nenhuma porta em escuta (dos seus processos).");
            return Ok(());
        }
        let lines: Vec<String> = ps.iter().map(|p| format!("{:>5}  {:<18} {:<14} pid {}", p.port, p.name, p.addr, p.pid)).collect();
        let Some((code, i)) = menu(&lines, "portas", "Enter encerra o processo (SIGTERM) · Alt+K força (SIGKILL)", &["Alt+k"], None) else { return Ok(()) };
        let sig = if code == 10 { "KILL" } else { "TERM" };
        let _ = Command::new("kill").args([&format!("-{sig}"), &ps[i].pid.to_string()]).status();
        std::thread::sleep(Duration::from_millis(400));
    }
}

fn menu_vpn(s: &Settings) -> Result<()> {
    loop {
        let v = vpns();
        let px = proxy_on();
        let mut lines: Vec<String> = v.iter().map(|(n, on)| format!("{}  VPN  {n}", if *on { "●" } else { "○" })).collect();
        lines.push(format!("{}  Proxy  {}:{}", if px { "●" } else { "○" }, s.dev.proxy_host, s.dev.proxy_port));
        let Some((_, i)) = menu(&lines, "vpn", "Enter liga/desliga · o proxy usa os ajustes do sistema (GTK/navegadores)", &[], None) else { return Ok(()) };
        if i < v.len() {
            let (n, on) = &v[i];
            let o = Command::new("nmcli").args(["connection", if *on { "down" } else { "up" }, "id", n]).output()?;
            if !o.status.success() {
                notify("VPN", String::from_utf8_lossy(&o.stderr).trim());
            }
        } else {
            set_proxy(s, !px);
        }
    }
}

fn menu_disks(s: &Settings) -> Result<()> {
    loop {
        let d = disks();
        if d.is_empty() {
            notify("Discos", "Nenhum disco removível.");
            return Ok(());
        }
        let lines: Vec<String> = d
            .iter()
            .map(|x| format!("{}  {:<16} {:>8}  {:<6} {}", if x.mount.is_some() { "●" } else { "○" }, if x.label.is_empty() { x.path.as_str() } else { x.label.as_str() }, x.size, x.fstype, x.mount.as_deref().unwrap_or("")))
            .collect();
        let Some((code, i)) = menu(&lines, "discos", "Enter monta/desmonta · Alt+E ejeta (desliga o dispositivo) · Alt+O abre na pasta", &["Alt+e", "Alt+o"], None) else { return Ok(()) };
        let x = &d[i];
        match (code, &x.mount) {
            (10, _) => {
                if x.mount.is_some() {
                    let _ = Command::new("udisksctl").args(["unmount", "-b", &x.path]).output();
                }
                let o = Command::new("udisksctl").args(["power-off", "-b", &x.parent]).output()?;
                notify("Discos", if o.status.success() { "Pode remover o dispositivo." } else { "Não foi possível ejetar (em uso?)." });
            }
            (11, Some(m)) => {
                let _ = Command::new(&s.apps.file_manager).arg(m).spawn();
                return Ok(());
            }
            (_, Some(_)) => {
                let o = Command::new("udisksctl").args(["unmount", "-b", &x.path]).output()?;
                if !o.status.success() {
                    notify("Discos", &format!("Não foi possível desmontar: {}", String::from_utf8_lossy(&o.stderr).trim()));
                }
            }
            (_, None) => {
                let o = Command::new("udisksctl").args(["mount", "-b", &x.path]).output()?;
                notify("Discos", String::from_utf8_lossy(if o.status.success() { &o.stdout } else { &o.stderr }).trim());
            }
        }
    }
}

fn menu_resources() -> Result<()> {
    loop {
        let sn = snapshot();
        let mut lines = vec![
            format!("CPU    {} {:>5.1}%   carga {}", bar_gauge(sn.cpu, 20), sn.cpu, sn.load),
            format!("RAM    {} {:>5.1}%   {} / {}  (swap {})", bar_gauge(sn.mem_used as f64 / sn.mem_total.max(1) as f64 * 100.0, 20), sn.mem_used as f64 / sn.mem_total.max(1) as f64 * 100.0, human_bytes(sn.mem_used), human_bytes(sn.mem_total), human_bytes(sn.swap_used)),
            format!("Disco  {} {:>5.1}%   {} / {}  (/)", bar_gauge(sn.disk_used as f64 / sn.disk_total.max(1) as f64 * 100.0, 20), sn.disk_used as f64 / sn.disk_total.max(1) as f64 * 100.0, human_bytes(sn.disk_used), human_bytes(sn.disk_total)),
            format!("Rede   ↓ {}/s   ↑ {}/s{}", human_bytes(sn.rx_s), human_bytes(sn.tx_s), sn.temp.map(|t| format!("      Temp {t:.0}°C")).unwrap_or_default()),
        ];
        let head = lines.len();
        for (pid, name, cpu, rss) in sn.procs.iter().take(10) {
            lines.push(format!("{:>6}  {:<20} {:>5.1}% CPU  {:>9}", pid, name, cpu, human_bytes(*rss)));
        }
        let mesg = "Enter nas linhas de cima atualiza · Enter num processo encerra (SIGTERM) · Alt+K força";
        let Some((code, i)) = menu(&lines, "recursos", mesg, &["Alt+k"], None) else { return Ok(()) };
        if i >= head {
            let (pid, ..) = &sn.procs[i - head];
            let _ = Command::new("kill").args([if code == 10 { "-KILL" } else { "-TERM" }, &pid.to_string()]).status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_porcelain() {
        let o = "# branch.oid abc\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -1\n1 .M N... 100644 100644 100644 a b src/x.rs\n1 M. N... 100644 100644 100644 a b src/y.rs\n? novo.txt\nu UU N... 1 1 1 1 a b c d\n";
        let g = parse_git(o).unwrap();
        assert_eq!((g.branch.as_str(), g.ahead, g.behind, g.staged, g.modified, g.untracked, g.conflicts), ("main", 2, 1, 1, 1, 1, 1));
        assert!(g.dirty());
        assert_eq!(g.text(), "main ●1 ✚1 ?1 ✖1 ↑2 ↓1");
        assert!(parse_git("fatal: not a git repo").is_none());
        assert!(!parse_git("# branch.head dev\n").unwrap().dirty());
    }

    #[test]
    fn folha_mais_nova() {
        // terminal 10 → shell 11 → vim 12 ; terminal 10 → shell 13 (mais novo, folha)
        let p = vec![P { pid: 10, ppid: 1, start: 1 }, P { pid: 11, ppid: 10, start: 5 }, P { pid: 12, ppid: 11, start: 6 }, P { pid: 13, ppid: 10, start: 9 }, P { pid: 99, ppid: 1, start: 99 }];
        assert_eq!(pick_leaf(&p, 10), 13);
        assert_eq!(pick_leaf(&p, 99), 99);
        assert_eq!(pick_leaf(&p, 11), 12);
    }

    #[test]
    fn containers_docker() {
        let o = "abc123\tweb\tnginx:1\tUp 2 hours\ndef456\tdb\tpostgres\tExited (0) 3 days ago\n";
        let c = parse_containers(o);
        assert_eq!(c.len(), 2);
        assert!(c[0].running && !c[1].running);
        assert_eq!(c[1].name, "db");
    }

    #[test]
    fn portas_ss() {
        let o = "LISTEN 0 511 127.0.0.1:3000 0.0.0.0:* users:((\"node\",pid=4242,fd=19))\nLISTEN 0 128 [::]:8080 [::]:* users:((\"python3\",pid=77,fd=3),(\"python3\",pid=78,fd=3))\nLISTEN 0 4096 0.0.0.0:22 0.0.0.0:*\n";
        let p = parse_ports(o);
        assert_eq!(p[0].port, 22);
        assert_eq!(p[0].pid, 0);
        let n = p.iter().find(|x| x.port == 3000).unwrap();
        assert_eq!((n.name.as_str(), n.pid, n.addr.as_str()), ("node", 4242, "127.0.0.1"));
        assert_eq!(p.iter().find(|x| x.port == 8080).unwrap().addr, "::");
    }

    #[test]
    fn nmcli_escapes() {
        assert_eq!(split_nm(r"Casa\: VPN:vpn:tun0"), vec!["Casa: VPN", "vpn", "tun0"]);
        assert_eq!(split_nm("a:b"), vec!["a", "b"]);
    }

    #[test]
    fn discos_removiveis() {
        let j = r#"{"blockdevices":[
          {"name":"sda","path":"/dev/sda","type":"disk","hotplug":false,"rm":false,"children":[{"name":"sda1","path":"/dev/sda1","type":"part","fstype":"ext4","hotplug":false,"mountpoint":"/"}]},
          {"name":"sdb","path":"/dev/sdb","type":"disk","hotplug":true,"rm":true,"children":[
            {"name":"sdb1","path":"/dev/sdb1","type":"part","label":"PEN","size":"14.6G","fstype":"vfat","hotplug":true,"mountpoint":"/run/media/u/PEN"},
            {"name":"sdb2","path":"/dev/sdb2","type":"part","fstype":"crypto_LUKS","hotplug":true}]}]}"#;
        let d = parse_disks(j);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].path.as_str(), d[0].parent.as_str(), d[0].label.as_str()), ("/dev/sdb1", "/dev/sdb", "PEN"));
        assert!(d[0].mount.is_some());
        assert!(parse_disks("lixo").is_empty());
    }

    #[test]
    fn cpu_e_bytes() {
        let a = parse_cpu("cpu  100 0 100 800 0 0 0 0 0 0\n").unwrap();
        let b = parse_cpu("cpu  150 0 150 900 0 0 0 0 0 0\n").unwrap();
        assert!((cpu_percent(a, b) - 50.0).abs() < 0.01);
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1536), "1.5 KB");
        assert_eq!(bar_gauge(50.0, 10), "█████░░░░░");
    }
}
