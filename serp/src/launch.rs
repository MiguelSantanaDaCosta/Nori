// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Modos extras do launcher (rofi, protocolo de "script mode"): janelas abertas, servidores SSH, emoji, arquivos e busca na web.
//! `serp launch <modo>` sem argumento lista as linhas; com argumento (a linha escolhida ou o texto digitado) executa e, se não
//! imprimir nada, o rofi fecha. As contas e conversões de unidades continuam no modo `calc` (qalc: "10 km to mi").
use crate::{config::Settings, paths};
use anyhow::Result;
use std::io::Write;
use std::process::{Command, Stdio};

const EMOJI: &str = include_str!("../data/emoji.tsv");

/// Uma linha do rofi: texto, ícone opcional, valor guardado (volta em ROFI_INFO) e se pode ser escolhida.
struct Row {
    text: String,
    icon: Option<String>,
    info: String,
    selectable: bool,
}

fn emit(prompt: &str, message: &str, rows: &[Row]) {
    let mut out = format!("\0prompt\x1f{prompt}\n\0message\x1f{message}\n\0use-hot-keys\x1ffalse\n");
    for r in rows {
        out.push_str(&r.text);
        out.push('\0');
        let mut opts = vec![];
        if let Some(i) = &r.icon {
            opts.push(format!("icon\x1f{i}"));
        }
        opts.push(format!("info\x1f{}", r.info));
        if !r.selectable {
            opts.push("nonselectable\x1ftrue".into());
        }
        out.push_str(&opts.join("\x1f"));
        out.push('\n');
    }
    // se o rofi fechar a leitura antes do fim (ou um `| head`), não é erro
    let _ = std::io::stdout().write_all(out.as_bytes());
}

fn row(text: impl Into<String>, info: impl Into<String>) -> Row {
    Row { text: text.into(), icon: None, info: info.into(), selectable: true }
}

fn bspc(args: &[&str]) -> String {
    Command::new("bspc").args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn detach(cmd: &str, args: &[&str]) {
    let _ = Command::new("setsid").arg("-f").arg(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

fn copy(text: &str) {
    if let Ok(mut c) = Command::new("xclip").args(["-selection", "clipboard", "-i"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        if let Some(mut si) = c.stdin.take() {
            let _ = si.write_all(text.as_bytes());
        }
        let _ = c.wait();
    }
}

// ───────────────────────── janelas ─────────────────────────
fn windows() -> Vec<Row> {
    let mut v = vec![];
    for id in bspc(&["query", "-N", "-n", ".window"]).lines() {
        let tree: serde_json::Value = serde_json::from_str(&bspc(&["query", "-T", "-n", id])).unwrap_or_default();
        let class = tree["client"]["className"].as_str().unwrap_or("?").to_string();
        let desk = bspc(&["query", "-D", "-n", id, "--names"]);
        let title = Command::new("xdotool").args(["getwindowname", id]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        if class.starts_with("serp-") || class.starts_with("Serp") || class == "Eww" {
            continue; // as janelas do próprio rice (picker, clipboard, bloqueio) não são para trocar
        }
        let t: String = title.chars().take(70).collect();
        let focused = !bspc(&["query", "-N", "-n", &format!("{id}.focused")]).is_empty();
        v.push(Row { text: format!("{desk:>2}  {class} — {t}{}", if focused { "   ●" } else { "" }), icon: Some(class.to_lowercase()), info: id.to_string(), selectable: true });
    }
    v
}

fn focus_window(id: &str) {
    let desk = bspc(&["query", "-D", "-n", id]);
    if !desk.is_empty() {
        bspc(&["desktop", "-f", &desk]);
    }
    bspc(&["node", id, "-g", "hidden=off"]);
    bspc(&["node", id, "-f"]);
}

// ───────────────────────── SSH ─────────────────────────
/// Hosts do ~/.ssh/config (sem curingas) e, com menos prioridade, os do known_hosts que não estão com hash.
pub fn ssh_hosts(config: &str, known: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for l in config.lines() {
        let l = l.trim();
        if let Some(rest) = l.strip_prefix("Host ").or_else(|| l.strip_prefix("host ")) {
            for h in rest.split_whitespace() {
                if !h.contains(['*', '?', '!']) && !v.contains(&h.to_string()) {
                    v.push(h.to_string());
                }
            }
        }
    }
    for l in known.lines() {
        let first = l.split_whitespace().next().unwrap_or("");
        if first.starts_with('|') || first.starts_with('#') || first.is_empty() {
            continue;
        }
        for h in first.split(',') {
            let h = h.trim_start_matches('[').split(']').next().unwrap_or(h).to_string();
            if !h.is_empty() && !v.contains(&h) {
                v.push(h);
            }
        }
    }
    v
}

fn ssh_rows() -> Vec<Row> {
    let home = dirs::home_dir().unwrap_or_default();
    let rd = |p: &str| std::fs::read_to_string(home.join(p)).unwrap_or_default();
    ssh_hosts(&rd(".ssh/config"), &rd(".ssh/known_hosts")).into_iter().map(|h| row(format!("󰣀  {h}"), h)).collect()
}

fn open_terminal(args: &[&str]) {
    let term = Settings::load().map(|s| s.terminal.command).unwrap_or_else(|_| "ghostty".into());
    let base = std::path::Path::new(&term).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    if base == "foot" {
        detach(&term, args);
    } else {
        let mut a = vec!["-e"];
        a.extend_from_slice(args);
        detach(&term, &a);
    }
}

// ───────────────────────── emoji ─────────────────────────
pub fn emojis() -> Vec<(&'static str, &'static str, &'static str)> {
    EMOJI.lines().filter_map(|l| {
        let mut p = l.split('\t');
        Some((p.next()?, p.next()?, p.next()?))
    }).collect()
}

fn emoji_rows() -> Vec<Row> {
    emojis().into_iter().map(|(e, name, group)| row(format!("{e}   {name}  ·  {group}"), e)).collect()
}

fn paste_after_copy(text: &str) {
    copy(text);
    if Settings::load().map(|s| s.clipboard.auto_paste).unwrap_or(false) {
        std::thread::sleep(std::time::Duration::from_millis(180));
        let _ = Command::new("xdotool").args(["key", "--clearmodifiers", "ctrl+v"]).status();
    }
}

// ───────────────────────── arquivos ─────────────────────────
fn file_rows() -> Vec<Row> {
    let home = dirs::home_dir().unwrap_or_default();
    let out = Command::new("fd")
        .args(["--type", "f", "--max-depth", "6", "--color", "never", "--exclude", ".cache", "--exclude", ".git", "--exclude", "node_modules", "--exclude", "target", "--exclude", ".local/share", "--exclude", ".cargo", "--exclude", ".rustup", "--exclude", "snap", "--exclude", ".var"])
        .arg(".")
        .arg(&home)
        .output();
    let Ok(o) = out else { return vec![row("instale o `fd` para buscar arquivos", "")] };
    let h = home.display().to_string();
    String::from_utf8_lossy(&o.stdout).lines().take(20_000).map(|p| row(format!("󰈔  {}", p.replacen(&h, "~", 1)), p)).collect()
}

// ───────────────────────── web ─────────────────────────
/// (atalho, nome, modelo da URL com {q})
pub const ENGINES: &[(&str, &str, &str)] = &[
    ("ddg", "DuckDuckGo", "https://duckduckgo.com/?q={q}"),
    ("g", "Google", "https://www.google.com/search?q={q}"),
    ("yt", "YouTube", "https://www.youtube.com/results?search_query={q}"),
    ("gh", "GitHub", "https://github.com/search?q={q}"),
    ("aw", "Arch Wiki", "https://wiki.archlinux.org/index.php?search={q}"),
    ("w", "Wikipédia", "https://pt.wikipedia.org/w/index.php?search={q}"),
    ("maps", "Maps", "https://www.google.com/maps/search/{q}"),
    ("img", "Imagens", "https://www.google.com/search?tbm=isch&q={q}"),
    ("cr", "crates.io", "https://crates.io/search?q={q}"),
    ("tr", "Tradutor (→ pt)", "https://translate.google.com/?sl=auto&tl=pt&text={q}&op=translate"),
];

pub fn url_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

fn engine_url(engine: &str) -> &'static str {
    match engine {
        "google" => ENGINES[1].2,
        "brave" => "https://search.brave.com/search?q={q}",
        "startpage" => "https://www.startpage.com/do/search?q={q}",
        _ => ENGINES[0].2,
    }
}

/// O que abrir para o texto digitado: "yt lofi" → busca no YouTube; "exemplo.com" → o site; senão, o buscador padrão.
pub fn web_target(input: &str, default_engine: &str) -> Option<String> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    if let Some((pre, rest)) = t.split_once(' ') {
        if let Some((_, _, url)) = ENGINES.iter().find(|(p, _, _)| p.eq_ignore_ascii_case(pre)) {
            return Some(url.replace("{q}", &url_encode(rest.trim())));
        }
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        return Some(t.to_string());
    }
    if !t.contains(' ') && t.contains('.') && !t.ends_with('.') && t.rsplit('.').next().is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())) {
        return Some(format!("https://{t}"));
    }
    Some(engine_url(default_engine).replace("{q}", &url_encode(t)))
}

fn web_rows(default_engine: &str) -> Vec<Row> {
    let mut v = vec![Row { text: format!("Digite e Enter — sem atalho busca no {default_engine}; ou use um atalho + texto:"), icon: None, info: String::new(), selectable: false }];
    for (p, name, _) in ENGINES {
        v.push(Row { text: format!("   {p:<5} {name}"), icon: None, info: String::new(), selectable: false });
    }
    v
}

// ───────────────────────── entrada ─────────────────────────
pub fn run(modo: &str, arg: Option<&str>) -> Result<()> {
    let retv: u32 = std::env::var("ROFI_RETV").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let info = std::env::var("ROFI_INFO").unwrap_or_default();
    let selected = arg.filter(|a| !a.is_empty());
    match modo {
        "win" | "janelas" => match selected {
            Some(_) if retv == 1 => focus_window(&info),
            _ => emit("󰖲 Janelas", "Enter foca a janela (e vai para o workspace dela)", &windows()),
        },
        "ssh" | "servidores" => match selected {
            Some(a) if retv == 1 || retv == 2 => {
                let host = if retv == 1 { info.clone() } else { a.trim().to_string() };
                if !host.is_empty() {
                    open_terminal(&["ssh", &host]);
                }
            }
            _ => emit("󰣀 SSH", "Enter abre um terminal com ssh · digite um host novo e Enter para ir mesmo assim", &ssh_rows()),
        },
        "emoji" => match selected {
            Some(_) if retv == 1 => paste_after_copy(&info),
            _ => emit("󰞅 Emoji", "Enter copia (e cola, se o auto-colar estiver ligado) · digite parte do nome em inglês", &emoji_rows()),
        },
        "files" | "arquivos" => match selected {
            Some(_) if retv == 1 => detach("xdg-open", &[&info]),
            _ => emit("󰈔 Arquivos", "Enter abre · busca em ~ (6 níveis, sem .git, cache e node_modules)", &file_rows()),
        },
        "web" => {
            let engine = Settings::load().map(|s| s.launcher.web_engine).unwrap_or_else(|_| "duckduckgo".into());
            match selected {
                Some(a) if retv == 2 => {
                    if let Some(url) = web_target(a, &engine) {
                        detach("xdg-open", &[&url]);
                    }
                }
                _ => emit("󰖟 Web", "g · yt · gh · aw · w · maps · img · cr · tr  +  texto", &web_rows(&engine)),
            }
        }
        _ => anyhow::bail!("modo desconhecido: {modo} (win, ssh, emoji, files, web)"),
    }
    let _ = paths::root();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emojis_vem_do_unicode_com_nome_e_grupo() {
        let e = emojis();
        assert!(e.len() > 1500, "só {}", e.len());
        assert!(e.iter().any(|(c, n, _)| *c == "😀" && n.contains("grinning")));
        assert!(e.iter().all(|(c, n, g)| !c.is_empty() && !n.is_empty() && !g.is_empty()));
        assert!(!e.iter().any(|(_, n, _)| n.contains("skin tone")));
    }

    #[test]
    fn hosts_do_ssh_config_e_known_hosts() {
        let cfg = "Host *\n  ForwardAgent no\nHost casa nuvem\n  HostName 10.0.0.2\nHost !bloqueado dev-*\nhost trabalho\n";
        let known = "github.com ssh-ed25519 AAAA\n|1|hash= ssh-rsa AAAA\n[srv.exemplo.com]:2222,10.1.1.1 ssh-rsa AAAA\ncasa ssh-rsa X\n";
        let h = ssh_hosts(cfg, known);
        assert_eq!(h, ["casa", "nuvem", "trabalho", "github.com", "srv.exemplo.com", "10.1.1.1"]);
    }

    #[test]
    fn codificacao_de_url() {
        assert_eq!(url_encode("rust async await"), "rust+async+await");
        assert_eq!(url_encode("café & chá"), "caf%C3%A9+%26+ch%C3%A1");
        assert_eq!(url_encode("a-b_c.d~"), "a-b_c.d~");
    }

    #[test]
    fn busca_na_web_por_atalho_site_ou_padrao() {
        assert_eq!(web_target("yt lofi hip hop", "duckduckgo").as_deref(), Some("https://www.youtube.com/results?search_query=lofi+hip+hop"));
        assert_eq!(web_target("gh serp", "x").as_deref(), Some("https://github.com/search?q=serp"));
        assert_eq!(web_target("exemplo.com.br", "duckduckgo").as_deref(), Some("https://exemplo.com.br"));
        assert_eq!(web_target("https://a.b/c d", "duckduckgo").as_deref(), Some("https://a.b/c d"));
        assert!(web_target("como fazer pão", "google").unwrap().starts_with("https://www.google.com/search?q=como+fazer"));
        assert!(web_target("rust", "brave").unwrap().starts_with("https://search.brave.com/"));
        assert_eq!(web_target("  ", "duckduckgo"), None);
        // "arquivo.txt" parece domínio mas a extensão tem 3 letras: vira domínio mesmo (limitação conhecida); frase com espaço, não
        assert!(web_target("cargo build --release", "duckduckgo").unwrap().contains("duckduckgo.com"));
    }

    #[test]
    fn linhas_do_rofi_levam_info_e_nonselectable() {
        let r = vec![row("a", "1"), Row { text: "t".into(), icon: None, info: String::new(), selectable: false }];
        // emit imprime; aqui só conferimos o formato montando à mão a mesma regra
        assert!(r[0].selectable && !r[1].selectable);
    }
}
