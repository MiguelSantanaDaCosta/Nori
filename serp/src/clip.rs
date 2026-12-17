// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Histórico do clipboard (Super+V): daemon que guarda texto e imagens, com expiração por idade,
//! e um seletor em lista (rofi). Dados em ~/.local/share/bspwm-serp/clipboard (somente o usuário lê).
use crate::{config::Settings, paths};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Entry {
    pub ts: u64,
    pub id: String,
    /// "text" ou "image"
    pub kind: String,
    pub text: String,
    /// nome do arquivo em img/ (imagens)
    pub file: String,
    pub bytes: u64,
    /// fixado: não expira, não conta no limite e sobrevive ao "limpar"
    pub pinned: bool,
}

pub fn dir() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".local/share/bspwm-serp/clipboard")
}

pub fn img_dir() -> PathBuf {
    dir().join("img")
}

fn history_file() -> PathBuf {
    dir().join("history.jsonl")
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// FNV-1a 64 bits, em hex: id estável para deduplicar.
fn hash(data: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn secure_dir(p: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(p)?;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// Histórico já sem os itens vencidos (grava de volta se algo expirou).
pub fn load_pruned(s: &Settings) -> Vec<Entry> {
    let mut all = load();
    let before = all.len();
    prune(&mut all, s, now());
    if all.len() != before {
        let _ = save(&all);
    }
    all
}

pub fn load() -> Vec<Entry> {
    let mut v: Vec<Entry> = std::fs::read_to_string(history_file()).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default();
    v.sort_by_key(|e| e.ts); // mais antigo primeiro, sempre
    v
}

pub fn save(entries: &[Entry]) -> Result<()> {
    secure_dir(&dir())?;
    let mut body = String::new();
    for e in entries {
        body.push_str(&serde_json::to_string(e)?);
        body.push('\n');
    }
    let tmp = dir().join("history.jsonl.tmp");
    std::fs::write(&tmp, body)?;
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    std::fs::rename(tmp, history_file())?;
    Ok(())
}

/// Remove o que passou da retenção, limita a quantidade e apaga imagens órfãs.
pub fn prune(entries: &mut Vec<Entry>, s: &Settings, at: u64) {
    let max_age = s.clipboard.retention_days.max(1) as u64 * 86_400;
    entries.retain(|e| e.pinned || at.saturating_sub(e.ts) <= max_age);
    let cap = s.clipboard.max_entries.max(10) as usize;
    let mut over = entries.iter().filter(|e| !e.pinned).count().saturating_sub(cap);
    // o mais antigo (não fixado) sai primeiro
    entries.retain(|e| {
        if e.pinned || over == 0 {
            return true;
        }
        over -= 1;
        false
    });
    if let Ok(rd) = std::fs::read_dir(img_dir()) {
        for f in rd.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if !entries.iter().any(|e| e.file == name) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
}

/// Insere (ou move para o topo) uma entrada, já aplicando a retenção.
pub fn add(mut e: Entry, s: &Settings) -> Result<()> {
    let mut all = load();
    if all.iter().any(|x| x.id == e.id && x.pinned) {
        e.pinned = true;
    }
    all.retain(|x| x.id != e.id);
    e.ts = now();
    all.push(e);
    prune(&mut all, s, now());
    save(&all)
}

enum Captured {
    Text(String),
    Image(Vec<u8>),
}

fn xclip(sel: &str, target: Option<&str>, secs: &str) -> Option<Vec<u8>> {
    let mut c = Command::new("timeout");
    c.args([secs, "xclip", "-selection", sel, "-o"]);
    if let Some(t) = target {
        c.args(["-t", t]);
    }
    let out = c.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    out.status.success().then_some(out.stdout)
}

fn read_selection(sel: &str, s: &Settings) -> Option<Captured> {
    let targets = String::from_utf8(xclip(sel, Some("TARGETS"), "1")?).ok()?;
    if s.clipboard.images && sel == "clipboard" && targets.lines().any(|t| t == "image/png") {
        let bytes = xclip(sel, Some("image/png"), "3")?;
        if !bytes.is_empty() && bytes.len() <= 8 * 1024 * 1024 {
            return Some(Captured::Image(bytes));
        }
        return None;
    }
    if !targets.lines().any(|t| matches!(t, "UTF8_STRING" | "STRING" | "text/plain" | "text/plain;charset=utf-8")) {
        return None;
    }
    let bytes = xclip(sel, None, "1")?;
    if bytes.is_empty() || bytes.len() > s.clipboard.max_item_kb.max(1) as usize * 1024 {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    (!text.trim().is_empty()).then_some(Captured::Text(text))
}

fn store(c: Captured, s: &Settings) -> Result<String> {
    match c {
        Captured::Text(t) => {
            let id = hash(t.as_bytes());
            add(Entry { id: id.clone(), kind: "text".into(), bytes: t.len() as u64, text: t, ..Default::default() }, s)?;
            Ok(id)
        }
        Captured::Image(b) => {
            let id = hash(&b);
            secure_dir(&img_dir())?;
            let file = format!("{id}.png");
            let p = img_dir().join(&file);
            if !p.exists() {
                std::fs::write(&p, &b)?;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600))?;
            }
            add(Entry { id: id.clone(), kind: "image".into(), file, bytes: b.len() as u64, ..Default::default() }, s)?;
            Ok(id)
        }
    }
}

fn pidfile() -> PathBuf {
    paths::state_dir().join("clip.pid")
}

/// Já existe outro daemon vivo?
fn other_daemon_alive() -> bool {
    let Ok(txt) = std::fs::read_to_string(pidfile()) else { return false };
    let Ok(pid) = txt.trim().parse::<u32>() else { return false };
    if pid == std::process::id() {
        return false;
    }
    std::fs::read(format!("/proc/{pid}/cmdline")).map(|c| String::from_utf8_lossy(&c).contains("clip")).unwrap_or(false)
}

// ── pausa (modo privado) ─────────────────────────────────────────────────────
// Enquanto pausado, o daemon NÃO grava nada (nem em disco): o que for copiado nesse período é descartado para sempre, mesmo depois de retomar.
fn pause_file() -> PathBuf {
    paths::state_dir().join("clip-pause")
}

/// Pausa por `minutes` minutos (0 = até você retomar).
pub fn pause(minutes: u64) -> Result<()> {
    std::fs::create_dir_all(paths::state_dir())?;
    let until = if minutes == 0 { 0 } else { now() + minutes * 60 };
    std::fs::write(pause_file(), until.to_string())?;
    Ok(())
}

pub fn resume() {
    let _ = std::fs::remove_file(pause_file());
}

/// Estado da pausa em `at`: None = gravando; Some(0) = pausado até retomar; Some(t) = pausado até t.
pub fn pause_until(at: u64) -> Option<u64> {
    let t = std::fs::read_to_string(pause_file()).ok()?;
    let until: u64 = t.trim().parse().ok()?;
    if until == 0 || until > at {
        Some(until)
    } else {
        let _ = std::fs::remove_file(pause_file());
        None
    }
}

pub fn paused() -> bool {
    pause_until(now()).is_some()
}

pub fn daemon() -> Result<()> {
    if other_daemon_alive() {
        return Ok(());
    }
    std::fs::create_dir_all(paths::state_dir())?;
    std::fs::write(pidfile(), std::process::id().to_string())?;
    secure_dir(&dir())?;
    let mut s = Settings::load()?;
    let (mut last_clip, mut last_prim) = (String::new(), String::new());
    let mut tick = 0u64;
    loop {
        if tick % 20 == 0 {
            s = Settings::load().unwrap_or(s);
            if !s.clipboard.enabled {
                let _ = std::fs::remove_file(pidfile());
                return Ok(());
            }
            // expiração mesmo sem copiar nada novo
            if tick % 1200 == 0 {
                let mut all = load();
                let before = all.len();
                prune(&mut all, &s, now());
                if all.len() != before {
                    let _ = save(&all);
                }
            }
        }
        tick += 1;
        for (sel, last) in [("clipboard", &mut last_clip), ("primary", &mut last_prim)] {
            if sel == "primary" && !s.clipboard.primary {
                continue;
            }
            if let Some(c) = read_selection(sel, &s) {
                let key = match &c {
                    Captured::Text(t) => hash(t.as_bytes()),
                    Captured::Image(b) => hash(b),
                };
                if key != *last {
                    *last = key;
                    // pausado: lembra o hash (para não gravar ao retomar) mas descarta o conteúdo
                    if !paused() {
                        let _ = store(c, &s);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

pub fn running() -> bool {
    Command::new("pgrep").args(["-u", &crate::paths::uid(), "-f", "serp clip daemon"]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

pub fn start() {
    if running() {
        return;
    }
    if let Ok(exe) = std::fs::canonicalize("/proc/self/exe") {
        let _ = Command::new("setsid").arg("-f").arg(exe).args(["clip", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

pub fn stop() {
    let _ = Command::new("sh").args(["-c", "pkill -u $(id -u) -f 'serp clip daemon'"]).status();
}

/// Fixa/desafixa. Devolve o novo estado.
pub fn toggle_pin(id: &str) -> Result<bool> {
    let mut all = load();
    let mut now_pinned = false;
    for e in all.iter_mut().filter(|e| e.id == id) {
        e.pinned = !e.pinned;
        now_pinned = e.pinned;
    }
    save(&all)?;
    Ok(now_pinned)
}

pub fn delete(id: &str) -> Result<()> {
    let mut all = load();
    all.retain(|e| e.id != id);
    if let Ok(s) = Settings::load() {
        prune(&mut all, &s, now());
    }
    save(&all)
}

/// Limpa o histórico, mantendo os fixados. Devolve quantos itens foram apagados.
pub fn clear_unpinned() -> Result<usize> {
    let mut all = load();
    let n = all.iter().filter(|e| !e.pinned).count();
    all.retain(|e| e.pinned);
    save(&all)?;
    if let Ok(s) = Settings::load() {
        prune(&mut all, &s, now());
    }
    Ok(n)
}

pub fn clear() -> Result<usize> {
    let n = load().len();
    let _ = std::fs::remove_file(history_file());
    if let Ok(rd) = std::fs::read_dir(img_dir()) {
        for f in rd.flatten() {
            let _ = std::fs::remove_file(f.path());
        }
    }
    Ok(n)
}

/// (itens, bytes, idade do mais antigo em segundos)
pub fn stats() -> (usize, u64, u64) {
    let all = Settings::load().map(|s| load_pruned(&s)).unwrap_or_else(|_| load());
    let oldest = all.iter().map(|e| e.ts).min().map(|t| now().saturating_sub(t)).unwrap_or(0);
    (all.len(), all.iter().map(|e| e.bytes).sum(), oldest)
}

pub fn age(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}min", secs / 60),
        3600..=86_399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

/// Texto de uma linha para a lista.
pub fn preview(e: &Entry) -> String {
    if e.kind == "image" {
        return format!("󰋩  imagem ({} KB)", (e.bytes + 1023) / 1024);
    }
    let mut lines = e.text.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("").replace('\t', " ");
    let extra = lines.count();
    let mut shown: String = first.chars().take(110).collect();
    if first.chars().count() > 110 {
        shown.push('…');
    }
    if extra > 0 {
        shown.push_str(&format!("  ⏎ +{extra}"));
    }
    shown
}

/// Coloca a entrada no clipboard. O xclip fica em segundo plano servindo a seleção.
pub fn copy(e: &Entry) -> Result<()> {
    let mut c = Command::new("xclip");
    c.args(["-selection", "clipboard"]);
    if e.kind == "image" {
        c.args(["-t", "image/png", "-i"]).arg(img_dir().join(&e.file));
        c.stdin(Stdio::null());
        let st = c.status().context("xclip")?;
        if !st.success() {
            bail!("xclip falhou ao copiar a imagem");
        }
    } else {
        c.arg("-i").stdin(Stdio::piped());
        let mut child = c.spawn().context("xclip")?;
        child.stdin.as_mut().context("stdin")?.write_all(e.text.as_bytes())?;
        drop(child.stdin.take());
        child.wait()?;
    }
    Ok(())
}

/// Seletor em lista. Enter copia; Alt+Delete apaga o item; Alt+Shift+Delete limpa tudo.
/// (Shift+Delete já é do rofi: usar como atalho customizado faz o rofi abrir um diálogo de erro.)
pub fn pick() -> Result<()> {
    match crate::clippick::run() {
        Ok(()) => Ok(()),
        Err(e) => {
            eprintln!("clipboard: janela própria falhou ({e:#}); usando o rofi");
            pick_rofi()
        }
    }
}

/// Plano B (rofi), se a janela própria não abrir.
pub fn pick_rofi() -> Result<()> {
    let s = Settings::load()?;
    let theme = paths::root().join("rofi/clipboard.rasi");
    loop {
        let mut all = load();
        let at = now();
        prune(&mut all, &s, at);
        all.reverse(); // mais novo primeiro
        if all.is_empty() {
            let _ = Command::new("rofi").args(["-e", "Histórico do clipboard vazio"]).arg("-theme").arg(&theme).status();
            return Ok(());
        }
        let mut input: Vec<u8> = vec![];
        for e in &all {
            let line = format!("{:>5}  {}", age(at.saturating_sub(e.ts)), preview(e));
            input.extend_from_slice(line.as_bytes());
            if e.kind == "image" {
                input.extend_from_slice(b"\0icon\x1f");
                input.extend_from_slice(img_dir().join(&e.file).to_string_lossy().as_bytes());
            }
            input.push(b'\n');
        }
        let mesg = format!("{} itens · guardados por {} dia(s) · Enter copia · Alt+Del apaga o item · Alt+Shift+Del limpa tudo", all.len(), s.clipboard.retention_days);
        let mut child = Command::new("rofi")
            .args(["-dmenu", "-i", "-format", "i", "-p", "", "-show-icons", "-kb-custom-1", "Alt+Delete", "-kb-custom-2", "Alt+Shift+Delete", "-mesg", &mesg, "-theme"])
            .arg(&theme)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("rofi")?;
        child.stdin.as_mut().context("stdin")?.write_all(&input)?;
        drop(child.stdin.take());
        let out = child.wait_with_output()?;
        let code = out.status.code().unwrap_or(1);
        let idx: Option<usize> = String::from_utf8_lossy(&out.stdout).trim().parse().ok();
        match (code, idx) {
            (0, Some(i)) if i < all.len() => {
                copy(&all[i])?;
                if s.clipboard.auto_paste {
                    std::thread::sleep(Duration::from_millis(180));
                    let _ = Command::new("xdotool").args(["key", "--clearmodifiers", "ctrl+v"]).status();
                }
                return Ok(());
            }
            (10, Some(i)) if i < all.len() => {
                let id = all[i].id.clone();
                let mut keep = load();
                keep.retain(|e| e.id != id);
                prune(&mut keep, &s, now());
                save(&keep)?;
            }
            (11, _) => {
                clear()?;
                return Ok(());
            }
            _ => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(ts: u64, id: &str, text: &str) -> Entry {
        Entry { ts, id: id.into(), kind: "text".into(), text: text.into(), bytes: text.len() as u64, ..Default::default() }
    }

    #[test]
    fn expira_por_idade_e_limita_quantidade() {
        let mut s = Settings::default();
        s.clipboard.retention_days = 3;
        s.clipboard.max_entries = 10;
        let at = 10 * 86_400;
        let mut v = vec![e(at - 4 * 86_400, "velho", "x"), e(at - 2 * 86_400, "ok", "y"), e(at - 10, "novo", "z")];
        prune(&mut v, &s, at);
        assert_eq!(v.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["ok", "novo"]);
        let mut many: Vec<Entry> = (0..25).map(|i| e(at - 25 + i, &format!("{i}"), "t")).collect();
        prune(&mut many, &s, at);
        assert_eq!(many.len(), 10);
        assert_eq!(many.last().unwrap().id, "24"); // ficam os mais novos
    }

    #[test]
    fn hash_estavel_e_diferente() {
        assert_eq!(hash(b"abc"), hash(b"abc"));
        assert_ne!(hash(b"abc"), hash(b"abd"));
    }

    #[test]
    fn previa_de_varias_linhas_e_idades() {
        assert_eq!(preview(&e(0, "a", "primeira\n\n  segunda\nterceira")), "primeira  ⏎ +2");
        assert_eq!(age(59), "59s");
        assert_eq!(age(3 * 3600), "3h");
        assert_eq!(age(2 * 86_400), "2d");
        let longa = "x".repeat(200);
        assert!(preview(&e(0, "a", &longa)).ends_with('…'));
    }

    #[test]
    fn fixados_nao_expiram_nem_contam_no_limite() {
        let s = Settings::default();
        let at = 10_000_000u64;
        let old = at - (s.clipboard.retention_days.max(1) as u64 + 5) * 86_400;
        let mut v = vec![
            Entry { pinned: true, ..e(old, "fixo-velho", "guardar para sempre") },
            e(old, "velho", "vence"),
            e(at - 10, "novo", "fica"),
        ];
        prune(&mut v, &s, at);
        let ids: Vec<&str> = v.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["fixo-velho", "novo"]);
        // limite: os fixados ficam mesmo acima do teto
        let cap = s.clipboard.max_entries.max(10) as usize;
        let mut many: Vec<Entry> = (0..cap + 5).map(|i| e(at - 100 + i as u64, &format!("t{i}"), "x")).collect();
        many.push(Entry { pinned: true, ..e(at - 500, "p", "fixo") });
        prune(&mut many, &s, at);
        assert_eq!(many.iter().filter(|x| !x.pinned).count(), cap);
        assert!(many.iter().any(|x| x.id == "p"));
    }
}

#[cfg(test)]
mod pause_tests {
    use super::*;

    #[test]
    fn pausa_com_prazo_e_sem_prazo() {
        let d = std::env::temp_dir().join(format!("nori-clip-pause-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("clip-pause");
        // a lógica de prazo, direto no arquivo (o caminho real depende do HOME)
        std::fs::write(&f, "0").unwrap();
        let read = |at: u64| -> Option<u64> {
            let until: u64 = std::fs::read_to_string(&f).ok()?.trim().parse().ok()?;
            if until == 0 || until > at { Some(until) } else { None }
        };
        assert_eq!(read(100), Some(0), "sem prazo");
        std::fs::write(&f, "200").unwrap();
        assert_eq!(read(100), Some(200));
        assert_eq!(read(300), None, "expirou");
        let _ = std::fs::remove_dir_all(&d);
    }
}
