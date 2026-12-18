// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Monitores e projetores: detecção (xrandr), layout, escala, rotação, espelhamento e hotplug.
use crate::{config::MonitorCfg, config::Settings, paths};
use anyhow::{Context, Result, bail};
use std::collections::HashMap;
use std::process::{Command, Stdio};

#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    pub rates: Vec<f32>,
    pub preferred: bool,
    /// modo em uso agora (marcado com * no xrandr)
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub name: String,
    pub connected: bool,
    pub primary: bool,
    /// geometria atual (w, h, x, y), se estiver ligado
    pub geo: Option<(u32, u32, i32, i32)>,
    pub modes: Vec<Mode>,
}

impl Output {
    pub fn internal(&self) -> bool {
        let n = self.name.to_uppercase();
        n.starts_with("EDP") || n.starts_with("LVDS") || n.starts_with("DSI")
    }
    /// modo nativo: o marcado como preferido (+) ou o primeiro da lista
    pub fn native(&self) -> Option<&Mode> {
        self.modes.iter().find(|m| m.preferred).or_else(|| self.modes.iter().find(|m| m.current)).or_else(|| self.modes.first())
    }
}

fn parse_geo(tok: &str) -> Option<(u32, u32, i32, i32)> {
    // 1920x1080+0+0
    let (wh, rest) = tok.split_once('+').map(|(a, b)| (a, format!("+{b}")))?;
    let (w, h) = wh.split_once('x')?;
    let mut it = rest.split('+').filter(|x| !x.is_empty());
    let x = it.next()?.parse().ok()?;
    let y = it.next()?.parse().ok()?;
    Some((w.parse().ok()?, h.parse().ok()?, x, y))
}

/// Interpreta a saída de `xrandr --query`.
pub fn parse(text: &str) -> Vec<Output> {
    let mut outs: Vec<Output> = vec![];
    for line in text.lines() {
        if line.starts_with("Screen") {
            continue;
        }
        if !line.starts_with(' ') && !line.starts_with('\t') {
            let mut t = line.split_whitespace();
            let Some(name) = t.next() else { continue };
            let status = t.next().unwrap_or("");
            let mut o = Output { name: name.to_string(), connected: status == "connected", primary: false, geo: None, modes: vec![] };
            for tok in t {
                if tok == "primary" {
                    o.primary = true;
                } else if tok.starts_with('(') {
                    break;
                } else if let Some(g) = parse_geo(tok) {
                    o.geo = Some(g);
                }
            }
            outs.push(o);
        } else if let Some(o) = outs.last_mut() {
            let mut t = line.split_whitespace();
            let Some(first) = t.next() else { continue };
            let res = first.trim_end_matches('i');
            let Some((w, h)) = res.split_once('x') else { continue };
            let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) else { continue };
            let mut rates = vec![];
            let mut preferred = false;
            let mut current = false;
            for r in t {
                if r.contains('+') {
                    preferred = true;
                }
                if r.contains('*') {
                    current = true;
                }
                if let Ok(v) = r.trim_end_matches(['*', '+']).parse::<f32>() {
                    rates.push(v);
                }
            }
            // interlaçado (…i) repete a resolução: guarda só a primeira
            if !o.modes.iter().any(|m| m.w == w && m.h == h) {
                o.modes.push(Mode { w, h, rates, preferred, current });
            }
        }
    }
    outs
}

pub fn query() -> Result<Vec<Output>> {
    let out = Command::new("xrandr").arg("--query").output().context("xrandr não encontrado")?;
    if !out.status.success() {
        bail!("xrandr falhou: {} (há um servidor X? rode dentro da sessão gráfica)", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

pub fn connected(outs: &[Output]) -> Vec<&Output> {
    outs.iter().filter(|o| o.connected).collect()
}

/// Retângulo lógico de uma saída no layout planejado.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub primary: bool,
    pub zoom: u32,
    pub mirror_of: Option<String>,
}

pub struct Plan {
    pub args: Vec<String>,
    pub layout: Vec<Placed>,
}

fn cfg_of<'a>(s: &'a Settings, name: &str) -> Option<&'a MonitorCfg> {
    s.monitors.iter().find(|m| m.name == name)
}

fn rel<'a>(placed: &'a HashMap<String, Placed>, pos: &str, kind: &str) -> Option<&'a Placed> {
    pos.strip_prefix(kind).and_then(|n| placed.get(n))
}

fn parse_mode(m: &str) -> Option<(u32, u32)> {
    let (w, h) = m.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// Monta o comando xrandr (e o layout resultante) a partir das configurações.
/// Devolve `None` se não há nada configurado (não mexe nos monitores).
pub fn plan(s: &Settings, outs: &[Output]) -> Option<Plan> {
    if s.monitors.is_empty() {
        return None;
    }
    let conn = connected(outs);
    if conn.is_empty() {
        return None;
    }
    // principal: o marcado na config, senão o atual do xrandr, senão o primeiro
    let primary = conn
        .iter()
        .find(|o| cfg_of(s, &o.name).map(|c| c.primary && c.enabled).unwrap_or(false))
        .or_else(|| conn.iter().find(|o| o.primary && cfg_of(s, &o.name).map(|c| c.enabled).unwrap_or(true)))
        .or_else(|| conn.iter().find(|o| cfg_of(s, &o.name).map(|c| c.enabled).unwrap_or(true)))?
        .name
        .clone();
    let mut order: Vec<&Output> = vec![];
    if let Some(p) = conn.iter().find(|o| o.name == primary) {
        order.push(p);
    }
    order.extend(conn.iter().filter(|o| o.name != primary));

    let mut args: Vec<String> = vec![];
    let mut placed: HashMap<String, Placed> = HashMap::new();
    let mut chain: Vec<String> = vec![];
    let mut layout: Vec<Placed> = vec![];
    for o in order {
        let d = MonitorCfg { name: o.name.clone(), ..Default::default() };
        let c = cfg_of(s, &o.name).unwrap_or(&d);
        args.push("--output".into());
        args.push(o.name.clone());
        if !c.enabled {
            args.push("--off".into());
            continue;
        }
        let native = o.native();
        let (mut w, mut h) = parse_mode(&c.mode).filter(|(w, h)| o.modes.iter().any(|m| m.w == *w && m.h == *h)).or_else(|| native.map(|m| (m.w, m.h))).unwrap_or((1920, 1080));
        if matches!(c.rotate.as_str(), "left" | "right") {
            std::mem::swap(&mut w, &mut h);
        }
        let zoom = c.scale.clamp(50, 400);
        let (mw, mh) = if matches!(c.rotate.as_str(), "left" | "right") { (h, w) } else { (w, h) };
        args.push("--mode".into());
        args.push(format!("{mw}x{mh}"));
        if c.rate > 0.0 {
            args.push("--rate".into());
            args.push(format!("{:.2}", c.rate));
        }
        args.push("--rotate".into());
        args.push(if ["normal", "left", "right", "inverted"].contains(&c.rotate.as_str()) { c.rotate.clone() } else { "normal".into() });

        // tamanho lógico = tamanho do modo / zoom
        let (mut lw, mut lh) = (((w as f32) * 100.0 / zoom as f32).round() as u32, ((h as f32) * 100.0 / zoom as f32).round() as u32);
        // posição
        let (mut x, mut y) = (0i32, 0i32);
        let mut mirror_of = None;
        let pos = c.position.as_str();
        if let Some(r) = rel(&placed, pos, "same-as:") {
            // espelho: cobre a mesma área da referência; se o tamanho difere, escala para caber (projetor)
            x = r.x;
            y = r.y;
            if (lw, lh) != (r.w, r.h) {
                args.push("--scale-from".into());
                args.push(format!("{}x{}", r.w, r.h));
                lw = r.w;
                lh = r.h;
            }
            mirror_of = Some(r.name.clone());
        } else if let Some(r) = rel(&placed, pos, "right-of:") {
            (x, y) = (r.x + r.w as i32, r.y);
        } else if let Some(r) = rel(&placed, pos, "left-of:") {
            (x, y) = (r.x - lw as i32, r.y);
        } else if let Some(r) = rel(&placed, pos, "above:") {
            (x, y) = (r.x, r.y - lh as i32);
        } else if let Some(r) = rel(&placed, pos, "below:") {
            (x, y) = (r.x, r.y + r.h as i32);
        } else if let Some(xy) = pos.strip_prefix("abs:") {
            if let Some((a, b)) = xy.split_once(',') {
                x = a.trim().parse().unwrap_or(0);
                y = b.trim().parse().unwrap_or(0);
            }
        } else if let Some(prev) = chain.last().and_then(|n| placed.get(n)) {
            // "auto": à direita do anterior
            (x, y) = (prev.x + prev.w as i32, prev.y);
        }
        if mirror_of.is_none() {
            args.push("--scale".into());
            let f = 100.0 / zoom as f32;
            args.push(format!("{f:.4}x{f:.4}"));
        }
        let pl = Placed { name: o.name.clone(), x, y, w: lw, h: lh, primary: o.name == primary, zoom, mirror_of };
        placed.insert(o.name.clone(), pl.clone());
        chain.push(o.name.clone());
        layout.push(pl);
    }
    // o xrandr não aceita posições negativas: desloca tudo
    let (minx, miny) = (layout.iter().map(|p| p.x).min().unwrap_or(0), layout.iter().map(|p| p.y).min().unwrap_or(0));
    for p in &mut layout {
        p.x -= minx;
        p.y -= miny;
    }
    // injeta --pos / --primary logo depois do --output de cada saída ligada
    let mut final_args: Vec<String> = vec![];
    let mut i = 0;
    while i < args.len() {
        final_args.push(args[i].clone());
        if args[i] == "--output" {
            final_args.push(args[i + 1].clone());
            let name = args[i + 1].clone();
            i += 1;
            if let Some(p) = layout.iter().find(|p| p.name == name) {
                final_args.push("--pos".into());
                final_args.push(format!("{}x{}", p.x, p.y));
                if p.primary {
                    final_args.push("--primary".into());
                }
            }
        }
        i += 1;
    }
    // saída DESCONECTADA mas ainda ativa (o driver mantém o modo depois de puxar o cabo): desliga, senão o X e o bspwm continuam com um
    // monitor fantasma e as janelas/workspaces dele não voltam para a tela principal
    for o in outs.iter().filter(|o| !o.connected && o.geo.is_some()) {
        final_args.push("--output".into());
        final_args.push(o.name.clone());
        final_args.push("--off".into());
    }
    Some(Plan { args: final_args, layout })
}

pub fn cmdline(args: &[String]) -> String {
    format!("xrandr {}", args.join(" "))
}

/// Aplica o plano. Devolve a linha de comando usada.
pub fn apply(s: &Settings, dry: bool) -> Result<Option<String>> {
    let outs = query()?;
    let Some(p) = plan(s, &outs) else { return Ok(None) };
    let line = cmdline(&p.args);
    // SERP_DISPLAY_DRY=1: finge aplicar (testes de interface sem mexer nas telas)
    if dry || std::env::var_os("SERP_DISPLAY_DRY").is_some() {
        return Ok(Some(line));
    }
    let out = Command::new("xrandr").args(&p.args).output().context("xrandr")?;
    if !out.status.success() {
        bail!("xrandr recusou a configuração: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let _ = std::fs::create_dir_all(paths::state_dir());
    let _ = std::fs::write(paths::state_dir().join("display-last"), &line);
    Ok(Some(line))
}

/// Configuração equivalente ao estado ATUAL do xrandr (usada para reverter com segurança).
pub fn snapshot(outs: &[Output]) -> Vec<MonitorCfg> {
    connected(outs)
        .iter()
        .map(|o| {
            let mut c = MonitorCfg { name: o.name.clone(), primary: o.primary, ..Default::default() };
            match o.geo {
                Some((w, h, x, y)) => {
                    c.mode = format!("{w}x{h}");
                    c.position = format!("abs:{x},{y}");
                }
                None => c.enabled = false,
            }
            c
        })
        .collect()
}

// ── presets (projetor) ───────────────────────────────────────────────────────

fn base_primary<'a>(conn: &[&'a Output]) -> Option<&'a Output> {
    conn.iter().find(|o| o.primary).or_else(|| conn.iter().find(|o| o.internal())).or_else(|| conn.first()).copied()
}

fn cfg(name: &str, position: &str, primary: bool) -> MonitorCfg {
    MonitorCfg { name: name.into(), primary, position: position.into(), ..Default::default() }
}

/// Estende: o principal à esquerda e cada novo monitor à direita do anterior.
pub fn preset_extend(outs: &[Output]) -> Vec<MonitorCfg> {
    let conn = connected(outs);
    let Some(p) = base_primary(&conn) else { return vec![] };
    let mut v = vec![cfg(&p.name, "auto", true)];
    let mut prev = p.name.clone();
    for o in conn.iter().filter(|o| o.name != p.name) {
        v.push(cfg(&o.name, &format!("right-of:{prev}"), false));
        prev = o.name.clone();
    }
    v
}

/// Duplica a tela do principal em todos os outros (escala para caber se a resolução for diferente).
pub fn preset_mirror(outs: &[Output]) -> Vec<MonitorCfg> {
    let conn = connected(outs);
    let Some(p) = base_primary(&conn) else { return vec![] };
    let mut v = vec![cfg(&p.name, "auto", true)];
    for o in conn.iter().filter(|o| o.name != p.name) {
        v.push(cfg(&o.name, &format!("same-as:{}", p.name), false));
    }
    v
}

/// Só uma saída ligada; as outras desligadas.
pub fn preset_only(outs: &[Output], keep: &str) -> Vec<MonitorCfg> {
    connected(outs)
        .iter()
        .map(|o| {
            let mut c = cfg(&o.name, "auto", o.name == keep);
            c.enabled = o.name == keep;
            c
        })
        .collect()
}

pub fn preset_internal(outs: &[Output]) -> Vec<MonitorCfg> {
    let conn = connected(outs);
    match conn.iter().find(|o| o.internal()).or_else(|| conn.first()) {
        Some(o) => preset_only(outs, &o.name.clone()),
        None => vec![],
    }
}

pub fn preset_external(outs: &[Output]) -> Vec<MonitorCfg> {
    let conn = connected(outs);
    match conn.iter().find(|o| !o.internal()).or_else(|| conn.first()) {
        Some(o) => preset_only(outs, &o.name.clone()),
        None => vec![],
    }
}

// ── integração com o bspwm e o resto ─────────────────────────────────────────

fn running(name: &str) -> bool {
    Command::new("pgrep").args(["-u", &crate::paths::uid(), "-x", name]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Nomes dos monitores que o X realmente tem ativos (`xrandr --listmonitors`).
fn active_monitors() -> Vec<String> {
    let out = Command::new("xrandr").arg("--listmonitors").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    out.lines().skip(1).filter_map(|l| l.split_whitespace().last().map(String::from)).collect()
}

/// O bspwm às vezes mantém um monitor que o X já desligou (a saída continua "existindo" desconectada): move os workspaces e janelas dele
/// para o monitor principal e o remove, para nada ficar preso numa tela que não existe mais.
pub fn consolidate_orphans() {
    let q = |args: &[&str]| Command::new("bspc").args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect::<Vec<_>>()).unwrap_or_default();
    let active = active_monitors();
    if active.is_empty() {
        return;
    }
    let bsp = q(&["query", "-M", "--names"]);
    let Some(target) = bsp.iter().find(|m| active.contains(m)).cloned() else { return };
    let Some(dest) = q(&["query", "-D", "-m", &target, "-d"]).into_iter().next() else { return };
    for m in bsp.iter().filter(|m| !active.contains(m)) {
        // janelas primeiro (um `bspc monitor -r` com janelas dentro as deixa soltas, sem dono)
        for n in q(&["query", "-N", "-m", m, "-n", ".window"]) {
            let _ = Command::new("bspc").args(["node", &n, "-d", &dest]).stderr(Stdio::null()).status();
        }
        for d in q(&["query", "-D", "-m", m, "-d"]) {
            let _ = Command::new("bspc").args(["desktop", &d, "-m", &target]).stderr(Stdio::null()).status();
        }
        // só remove se não sobrou nenhuma janela
        if q(&["query", "-N", "-m", m, "-n", ".window"]).is_empty() {
            let _ = Command::new("bspc").args(["monitor", m, "-r"]).stderr(Stdio::null()).status();
        }
    }
}

/// Depois de mudar monitores: reaplica o filtro noturno e reinicia o bspwm (relê os monitores,
/// refaz os workspaces e reabre a barra). Não faz nada fora de uma sessão bspwm.
pub fn refresh_session(s: &Settings) {
    if std::env::var_os("SERP_NO_RELOAD").is_some() || !running("bspwm") {
        return;
    }
    crate::hooks::run("monitors", &[]);
    consolidate_orphans();
    crate::night::restart(s);
    let _ = Command::new("bspc").args(["wm", "-r"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Assinatura dos monitores conectados (nome + modo atual), para detectar hotplug.
pub fn signature(outs: &[Output]) -> String {
    // nome + resolução atual: uma troca de modo na MESMA conexão também é um evento (o vigia reaplica e atualiza a assinatura depois, sem ciclo)
    let mut v: Vec<String> = connected(outs).iter().map(|o| match o.geo {
        Some((w, h, _, _)) => format!("{}@{w}x{h}", o.name),
        None => format!("{}@off", o.name),
    }).collect();
    v.sort();
    v.join(",")
}

/// Nomes das saídas conectadas.
fn connected_names(outs: &[Output]) -> Vec<String> {
    connected(outs).iter().map(|o| o.name.clone()).collect()
}

/// Autoconfiguração de monitores que ACABARAM de aparecer (`newly`). Função pura.
///
/// Um monitor recém-conectado é tratado como novo quando não tem configuração **ou** quando a configuração guardada o deixa desligado
/// (sobra de uma desconexão ou de um teste: sem isso ele voltava a ficar apagado para sempre). Se a configuração salva já o deixa ligado,
/// ela é respeitada. Só os monitores novos mudam: escala, rotação e posição dos que já existiam ficam como estão.
/// `policy`: extend (padrão) | mirror | nothing. Devolve a nova lista de monitores, ou None se nada deve mudar.
pub fn auto_configure(current: &[MonitorCfg], outs: &[Output], newly: &[String], policy: &str) -> Option<Vec<MonitorCfg>> {
    if policy == "nothing" {
        return None;
    }
    let conn = connected(outs);
    let needs: Vec<&String> = newly.iter().filter(|n| conn.iter().any(|o| &o.name == *n)).filter(|n| current.iter().find(|c| &c.name == *n).map(|c| !c.enabled).unwrap_or(true)).collect();
    if needs.is_empty() {
        return None;
    }
    let mut v: Vec<MonitorCfg> = current.to_vec();
    // quem já está ligado e conectado, em ordem de montagem (o principal primeiro)
    let primary = v.iter().find(|c| c.primary && c.enabled && conn.iter().any(|o| o.name == c.name)).map(|c| c.name.clone()).or_else(|| base_primary(&conn).map(|o| o.name.clone()))?;
    let mut chain: Vec<String> = vec![primary.clone()];
    for c in &v {
        if c.enabled && c.name != primary && conn.iter().any(|o| o.name == c.name) && !needs.contains(&&c.name) {
            chain.push(c.name.clone());
        }
    }
    for n in needs {
        let position = match policy {
            "mirror" => format!("same-as:{primary}"),
            _ => format!("right-of:{}", chain.last().cloned().unwrap_or_else(|| primary.clone())),
        };
        match v.iter_mut().find(|c| &c.name == n) {
            Some(c) => {
                c.enabled = true;
                c.primary = false;
                c.position = position;
                c.mode = "auto".into();
            }
            None => v.push(cfg(n, &position, false)),
        }
        if policy != "mirror" {
            chain.push(n.clone());
        }
    }
    if !v.iter().any(|c| c.primary) {
        if let Some(c) = v.iter_mut().find(|c| c.name == primary) {
            c.primary = true;
        }
    }
    Some(v)
}

/// Vigia hotplug: ao conectar/desconectar um monitor, aplica a configuração salva e a autoconfiguração (`display.on_connect`) para os novos.
pub fn watch() -> Result<()> {
    let first = query()?;
    let mut last = signature(&first);
    let mut last_names = connected_names(&first);
    loop {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let mut s = Settings::load()?;
        if !s.display.hotplug {
            return Ok(());
        }
        let Ok(outs) = query() else { continue };
        let sig = signature(&outs);
        if sig == last {
            continue;
        }
        last = sig;
        let names = connected_names(&outs);
        let newly: Vec<String> = names.iter().filter(|n| !last_names.contains(n)).cloned().collect();
        last_names = names;
        if let Some(cfgs) = auto_configure(&s.monitors, &outs, &newly, &s.display.on_connect) {
            s.monitors = cfgs;
            let _ = s.save();
            let _ = Command::new("notify-send").args(["-a", "serp", "Monitor conectado", &format!("{} configurado automaticamente ({})", newly.join(", "), s.display.on_connect)]).spawn();
        }
        if apply(&s, false).is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(800));
            refresh_session(&s);
            if let Ok(o) = query() {
                last = signature(&o);
                last_names = connected_names(&o);
            }
        }
    }
}

/// `serp display auto`: faz agora o que o vigia faz ao plugar: todo monitor conectado que está desligado/sem configuração é ligado pela política.
pub fn auto_now(s: &mut Settings) -> Result<Option<String>> {
    let outs = query()?;
    let off: Vec<String> = connected(&outs).iter().filter(|o| o.geo.is_none() || cfg_of(s, &o.name).map(|c| !c.enabled).unwrap_or(true)).map(|o| o.name.clone()).collect();
    let policy = if s.display.on_connect == "nothing" { "extend".to_string() } else { s.display.on_connect.clone() };
    match auto_configure(&s.monitors, &outs, &off, &policy) {
        Some(cfgs) => {
            s.monitors = cfgs;
            s.save()?;
            let line = apply(s, false)?;
            std::thread::sleep(std::time::Duration::from_millis(800));
            refresh_session(s);
            Ok(line)
        }
        None => Ok(None),
    }
}

pub fn watch_running() -> bool {
    Command::new("pgrep").args(["-u", &crate::paths::uid(), "-f", "serp display watch"]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

pub fn start_watch() {
    if watch_running() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new("setsid").arg("-f").arg(exe).args(["display", "watch"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

pub fn stop_watch() {
    let _ = Command::new("sh").args(["-c", "pkill -u $(id -u) -f 'serp display watch'"]).status();
}

/// Menu rápido (rofi) para projetor: duplicar, estender, só externo, só interno.
pub fn menu() -> Result<()> {
    let items = ["󰍹  Duplicar telas", "󰍺  Estender para a direita", "󰹑  Só o monitor externo", "󰌢  Só a tela interna", "󰑓  Reaplicar configuração"];
    let theme = paths::root().join("rofi/power.rasi");
    let mut child = Command::new("rofi")
        .args(["-dmenu", "-i", "-p", "", "-theme"])
        .arg(&theme)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("rofi")?;
    {
        use std::io::Write;
        let stdin = child.stdin.as_mut().context("stdin")?;
        stdin.write_all(items.join("\n").as_bytes())?;
    }
    let out = child.wait_with_output()?;
    let choice = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if choice.is_empty() {
        return Ok(());
    }
    let mut s = Settings::load()?;
    let outs = query()?;
    let cfgs = if choice.contains("Duplicar") {
        preset_mirror(&outs)
    } else if choice.contains("Estender") {
        preset_extend(&outs)
    } else if choice.contains("externo") {
        preset_external(&outs)
    } else if choice.contains("interna") {
        preset_internal(&outs)
    } else {
        s.monitors.clone()
    };
    if !cfgs.is_empty() {
        s.monitors = cfgs;
        s.save()?;
    }
    apply(&s, false)?;
    std::thread::sleep(std::time::Duration::from_millis(800));
    refresh_session(&s);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Screen 0: minimum 320 x 200, current 3840 x 1080, maximum 16384 x 16384
eDP connected primary 1920x1080+0+0 (normal left inverted right x axis y axis) 344mm x 194mm
   1920x1080     60.00*+  48.00  
   1280x720      60.00  
HDMI-A-0 connected 1920x1080+1920+0 (normal left inverted right x axis y axis) 527mm x 296mm
   1920x1080     60.00 +  50.00  
   1024x768      60.00  
   1920x1080i    60.00  
DP-1 disconnected (normal left inverted right x axis y axis)
";

    fn outs2(hdmi_geo: &str) -> Vec<Output> {
        parse(&format!("eDP connected primary 1920x1080+0+0 (normal) 344mm x 194mm\n   1920x1080 60.00*+\nHDMI-A-0 connected {hdmi_geo}(normal) 0mm x 0mm\n   1600x900 60.00 +\n"))
    }

    #[test]
    fn monitor_novo_com_config_desligada_e_ligado_pela_politica() {
        let outs = outs2("");
        let mut edp = cfg("eDP", "auto", true);
        edp.scale = 125;
        let mut hdmi = cfg("HDMI-A-0", "right-of:eDP", false);
        hdmi.enabled = false; // sobra de desconexão/teste
        let r = auto_configure(&[edp.clone(), hdmi], &outs, &["HDMI-A-0".into()], "extend").unwrap();
        let h = r.iter().find(|c| c.name == "HDMI-A-0").unwrap();
        assert!(h.enabled && h.position == "right-of:eDP" && !h.primary);
        assert_eq!(r.iter().find(|c| c.name == "eDP").unwrap().scale, 125, "o monitor que já existia não muda");
        // sem configuração nenhuma
        let r = auto_configure(&[edp.clone()], &outs, &["HDMI-A-0".into()], "extend").unwrap();
        assert_eq!(r.len(), 2);
        // espelhar
        let r = auto_configure(&[edp.clone()], &outs, &["HDMI-A-0".into()], "mirror").unwrap();
        assert_eq!(r[1].position, "same-as:eDP");
        // "nothing" e config já ligada: nada muda
        assert!(auto_configure(&[edp.clone()], &outs, &["HDMI-A-0".into()], "nothing").is_none());
        let on = cfg("HDMI-A-0", "left-of:eDP", false);
        assert!(auto_configure(&[edp.clone(), on], &outs, &["HDMI-A-0".into()], "extend").is_none(), "config ligada é respeitada");
        // monitor que não está conectado não é configurado
        assert!(auto_configure(&[edp], &parse("eDP connected primary 1920x1080+0+0 (normal) 1mm x 1mm\n"), &["HDMI-A-0".into()], "extend").is_none());
    }

    #[test]
    fn varios_monitores_novos_encadeiam_para_a_direita() {
        let outs = parse("eDP connected primary 1920x1080+0+0 (normal) 1mm x 1mm\nHDMI-A-0 connected (normal) 0mm x 0mm\nDP-1 connected (normal) 0mm x 0mm\n");
        let r = auto_configure(&[cfg("eDP", "auto", true)], &outs, &["HDMI-A-0".into(), "DP-1".into()], "extend").unwrap();
        assert_eq!(r.iter().find(|c| c.name == "HDMI-A-0").unwrap().position, "right-of:eDP");
        assert_eq!(r.iter().find(|c| c.name == "DP-1").unwrap().position, "right-of:HDMI-A-0");
    }

    #[test]
    fn assinatura_muda_com_a_conexao_e_com_o_modo() {
        let mk = |geo: &str| parse(&format!("eDP connected primary 1920x1080+0+0 (normal) 344mm x 194mm\nHDMI-A-0 connected {geo} (normal) 0mm x 0mm\n"));
        let a = signature(&mk("1366x768+1920+0"));
        assert_eq!(a, signature(&mk("1366x768+1920+0")), "estável");
        assert_ne!(a, signature(&mk("1920x1080+1920+0")), "mudança de modo na mesma conexão");
        assert_ne!(a, signature(&parse("eDP connected primary 1920x1080+0+0 (normal) 344mm x 194mm\n")), "desconexão");
        assert_eq!(a, signature(&mk("1366x768+3000+0")), "só a posição mudar (efeito do nosso próprio apply) não reaplica");
    }

    #[test]
    fn desconectado_mas_ativo_e_desligado() {
        let txt = "Screen 0: minimum 320 x 200, current 3286 x 1080, maximum 16384 x 16384\neDP connected primary 1920x1080+0+0 (normal left inverted right x axis y axis) 344mm x 194mm\n   1920x1080     60.00*+\nHDMI-A-0 disconnected 1366x768+1920+0 (normal left inverted right x axis y axis) 0mm x 0mm\n";
        let outs = parse(txt);
        let mut s = Settings::default();
        s.monitors = vec![cfg("eDP", "auto", true)];
        let p = plan(&s, &outs).unwrap();
        let l = cmdline(&p.args);
        assert!(l.contains("--output HDMI-A-0 --off"), "{l}");
        // sem geometria (realmente desligada): não precisa mexer
        let outs2 = parse(&txt.replace(" 1366x768+1920+0", ""));
        assert!(!cmdline(&plan(&s, &outs2).unwrap().args).contains("HDMI-A-0"));
    }

    #[test]
    fn parse_saida_real() {
        let o = parse(SAMPLE);
        assert_eq!(o.len(), 3);
        assert!(o[0].connected && o[0].primary && o[0].internal());
        assert_eq!(o[0].geo, Some((1920, 1080, 0, 0)));
        assert_eq!(o[1].geo, Some((1920, 1080, 1920, 0)));
        assert!(!o[2].connected);
        // interlaçado não duplica a resolução
        assert_eq!(o[1].modes.iter().filter(|m| m.w == 1920).count(), 1);
        assert_eq!(o[1].native().map(|m| (m.w, m.h)), Some((1920, 1080)));
    }

    #[test]
    fn sem_preferido_usa_o_modo_atual() {
        let txt = "Screen 0: minimum 160 x 160, current 1280 x 720, maximum 1600 x 1200
default connected 1280x720+0+0 (normal left inverted right x axis y axis) 0mm x 0mm
   1600x1200      0.00  
   1280x720       0.00 *
";
        let o = parse(txt);
        assert_eq!(o[0].native().map(|m| (m.w, m.h)), Some((1280, 720)));
    }

    #[test]
    fn plano_estender_e_escala() {
        let outs = parse(SAMPLE);
        let mut s = Settings::default();
        s.monitors = preset_extend(&outs);
        s.monitors[1].scale = 200;
        let p = plan(&s, &outs).unwrap();
        // o externo com zoom 200% ocupa 960x540 lógicos, à direita do principal
        let ext = p.layout.iter().find(|l| l.name == "HDMI-A-0").unwrap();
        assert_eq!((ext.x, ext.w, ext.h), (1920, 960, 540));
        let line = cmdline(&p.args);
        assert!(line.contains("--output eDP --pos 0x0 --primary --mode 1920x1080"), "{line}");
        assert!(line.contains("--scale 0.5000x0.5000"), "{line}");
    }

    #[test]
    fn espelho_com_resolucao_diferente_usa_scale_from() {
        let mut outs = parse(SAMPLE);
        outs[1].modes = vec![Mode { w: 1024, h: 768, rates: vec![60.0], preferred: true, current: false }];
        let mut s = Settings::default();
        s.monitors = preset_mirror(&outs);
        let p = plan(&s, &outs).unwrap();
        let line = cmdline(&p.args);
        assert!(line.contains("--scale-from 1920x1080"), "{line}");
        let ext = p.layout.iter().find(|l| l.name == "HDMI-A-0").unwrap();
        assert_eq!((ext.x, ext.y), (0, 0));
        assert_eq!(ext.mirror_of.as_deref(), Some("eDP"));
    }

    #[test]
    fn so_externo_desliga_o_interno_e_posicao_nao_fica_negativa() {
        let outs = parse(SAMPLE);
        let mut s = Settings::default();
        s.monitors = preset_external(&outs);
        let line = cmdline(&plan(&s, &outs).unwrap().args);
        assert!(line.contains("--output eDP --off"), "{line}");
        // esquerda do principal -> nada negativo
        s.monitors = preset_extend(&outs);
        s.monitors[1].position = "left-of:eDP".into();
        let p = plan(&s, &outs).unwrap();
        assert!(p.layout.iter().all(|l| l.x >= 0 && l.y >= 0));
        assert_eq!(p.layout.iter().find(|l| l.name == "eDP").unwrap().x, 1920);
    }

    #[test]
    fn rotacao_troca_largura_e_altura() {
        let outs = parse(SAMPLE);
        let mut s = Settings::default();
        s.monitors = preset_extend(&outs);
        s.monitors[1].rotate = "left".into();
        let p = plan(&s, &outs).unwrap();
        let ext = p.layout.iter().find(|l| l.name == "HDMI-A-0").unwrap();
        assert_eq!((ext.w, ext.h), (1080, 1920));
        assert!(cmdline(&p.args).contains("--rotate left"));
    }
}

/// Confere a tela REAL contra o que a configuração pede (posição de cada saída ligada). Vazio = bate.
pub fn mismatches(s: &Settings, outs: &[Output]) -> Vec<String> {
    let Some(p) = plan(s, outs) else { return vec![] };
    let mut v = vec![];
    for placed in &p.layout {
        match outs.iter().find(|o| o.name == placed.name) {
            Some(Output { geo: Some((_, _, x, y)), .. }) if (*x, *y) == (placed.x, placed.y) => {}
            Some(Output { geo: Some((_, _, x, y)), .. }) => v.push(format!("{} está em {x},{y} e devia estar em {},{}", placed.name, placed.x, placed.y)),
            Some(_) => v.push(format!("{} deveria estar ligada e está desligada", placed.name)),
            None => v.push(format!("{} não aparece no xrandr", placed.name)),
        }
    }
    v
}
