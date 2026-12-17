// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Suporte ao tmux: tema gerado com as cores do wallpaper, instalação segura no `tmux.conf` do usuário, sessão por terminal.
//!
//! Princípio: **nunca mexer no que o usuário já tem**. A instalação só ACRESCENTA, no fim do `tmux.conf`, um bloco de três linhas entre marcadores:
//!
//! ```text
//! # >>> nori (gerenciado pelo Nori: `nori tmux restore` remove) >>>
//! source-file -q ~/.config/bspwm-serp/generated/tmux.conf
//! # <<< nori <<<
//! ```
//!
//! Antes de mudar, a versão original do arquivo é copiada para `~/.local/state/bspwm-serp/tmux-backup/` (uma vez; reinstalar não sobrescreve o
//! backup) junto com um `manifest.json`. `restore` devolve o arquivo **exatamente** como estava (byte a byte) ou, se você editou o arquivo
//! depois, remove só o bloco do Nori e preserva as suas edições.
//!
//!   nori tmux install | restore | status | reload | shell | overview
use crate::config::Settings;
use crate::palette::Palette;
use crate::paths;
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const BEGIN: &str = "# >>> nori (gerenciado pelo Nori: `nori tmux restore` remove) >>>";
pub const END: &str = "# <<< nori <<<";

pub fn generated_path() -> PathBuf {
    paths::root().join("generated/tmux.conf")
}

fn backup_dir() -> PathBuf {
    paths::state_dir().join("tmux-backup")
}

/// Arquivo de configuração do usuário: `~/.tmux.conf` se existir, senão `~/.config/tmux/tmux.conf` se existir; se nenhum existir, `~/.tmux.conf`.
pub fn user_conf() -> PathBuf {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
    let a = home.join(".tmux.conf");
    let b = home.join(".config/tmux/tmux.conf");
    if a.exists() {
        a
    } else if b.exists() {
        b
    } else {
        a
    }
}

/// Shell do usuário: `$SHELL`, a menos que seja vazio ou `/bin/sh` (sessões gráficas costumam ter isso); aí vale o do `passwd` (ex.: zsh).
pub fn user_shell() -> Option<String> {
    let env = std::env::var("SHELL").ok().filter(|s| !s.is_empty());
    if let Some(e) = env.as_ref().filter(|e| !matches!(e.as_str(), "/bin/sh" | "/usr/bin/sh")) {
        return Some(e.clone());
    }
    let user = std::env::var("USER").unwrap_or_default();
    let out = Command::new("getent").args(["passwd", &user]).output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout).to_string();
    let sh = line.trim().rsplit(':').next()?.to_string();
    if sh.starts_with('/') && !sh.ends_with("nologin") && !sh.ends_with("/false") { Some(sh) } else { env }
}

pub fn tmux_present() -> bool {
    Command::new("tmux").arg("-V").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// O bloco que entra no fim do tmux.conf (termina com uma quebra de linha).
pub fn block(generated: &Path) -> String {
    format!("{BEGIN}\nsource-file -q {}\n{END}\n", generated.display())
}

// ───────────────────────── geração do tema ─────────────────────────
/// Conteúdo de generated/tmux.conf (função pura, testada).
pub fn render_conf(s: &Settings, pal: &Palette) -> String {
    let t = &s.tmux;
    let c = |k: &str, d: &str| pal.get(k).cloned().unwrap_or_else(|| d.to_string());
    let (bg, surf, text, sub) = (c("bg", "#181825"), c("surface", "#313244"), c("text", "#cdd6f4"), c("subtext", "#a6adc8"));
    let (pri, onpri, sec, err, out) = (c("primary", "#cba6f7"), c("on_primary", "#181825"), c("secondary", "#89b4fa"), c("error", "#f38ba8"), c("outline", "#6c7086"));
    let (pc, onpc) = (c("primary_container", "#45475a"), c("on_primary_container", "#cdd6f4"));
    let mut o = String::from("# GERADO pelo serp/Nori — não edite: mude em `nori` → Tmux\n");
    if let Some(sh) = user_shell().filter(|s| s != "/bin/sh" && s != "/usr/bin/sh") {
        o += &format!("set -g default-shell {sh}\n");
    }
    if t.titles {
        o += "set -g set-titles on\nset -g set-titles-string \"[#S] #I:#W\"\n";
    }
    if t.mouse {
        o += "set -g mouse on\n";
    }
    if t.vi_keys {
        o += "set -g mode-keys vi\n";
    }
    if t.clipboard {
        o += "set -g set-clipboard on\n";
    }
    if t.passthrough {
        o += "set -g allow-passthrough on\n";
    }
    if t.history > 0 {
        o += &format!("set -g history-limit {}\n", t.history);
    }
    let pos = if t.status_position == "top" { "top" } else { "bottom" };
    o += &format!("set -g status on\nset -g status-position {pos}\nset -g status-interval 5\nset -g status-left-length 40\nset -g status-right-length 80\n");
    // cores comuns
    o += &format!(
        "set -g pane-border-style \"fg={out}\"\nset -g pane-active-border-style \"fg={pri}\"\n\
         set -g message-style \"bg={surf},fg={text}\"\nset -g message-command-style \"bg={surf},fg={pri}\"\n\
         set -g mode-style \"bg={pc},fg={onpc}\"\nset -g copy-mode-match-style \"bg={sec},fg={bg}\"\nset -g copy-mode-current-match-style \"bg={pri},fg={onpri}\"\n\
         set -g clock-mode-colour \"{pri}\"\nset -g display-panes-colour \"{sub}\"\nset -g display-panes-active-colour \"{pri}\"\n\
         set -g window-status-activity-style \"fg={sec}\"\nset -g window-status-bell-style \"bg={err},fg={bg}\"\n"
    );
    match t.style.as_str() {
        "classico" => {
            o += &format!(
                "set -g status-style \"bg={surf},fg={text}\"\nset -g status-left \"#[bg={pri},fg={onpri},bold] #S #[default] \"\n\
                 set -g window-status-separator \"\"\nset -g window-status-format \" #I:#W \"\n\
                 set -g window-status-current-format \"#[bg={pri},fg={onpri},bold] #I:#W #[default]\"\n\
                 set -g status-right \"#[fg={sub}] %H:%M  %d-%b \"\n"
            );
        }
        "minimalista" => {
            o += &format!(
                "set -g status-style \"bg={bg},fg={sub}\"\nset -g status-left \"\"\n\
                 set -g window-status-separator \"\"\nset -g window-status-format \"#I \"\n\
                 set -g window-status-current-format \"#[fg={pri},bold]#I #W #[default]\"\n\
                 set -g status-right \"#[fg={sub}]%H:%M \"\n"
            );
        }
        _ => {
            // pílulas: cantos arredondados com os glifos Nerd Font (E0B6 / E0B4)
            let (l, r) = ('\u{e0b6}', '\u{e0b4}');
            o += &format!(
                "set -g status-style \"bg={bg},fg={text}\"\n\
                 set -g status-left \"#[fg={pri},bg={bg}]{l}#[bg={pri},fg={onpri},bold] #S #[fg={pri},bg={bg}]{r} \"\n\
                 set -g window-status-separator \" \"\nset -g window-status-format \"#[fg={sub}] #I #W \"\n\
                 set -g window-status-current-format \"#[fg={pc},bg={bg}]{l}#[bg={pc},fg={onpc},bold]#I #W#[fg={pc},bg={bg}]{r}#[default]\"\n\
                 set -g status-right \"#[fg={surf},bg={bg}]{l}#[bg={surf},fg={text}] %d %b  %H:%M #[fg={surf},bg={bg}]{r}\"\n"
            );
        }
    }
    o
}

// ───────────────────────── instalação / restauração ─────────────────────────
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Manifest {
    /// arquivo que recebeu o bloco
    conf: String,
    /// o arquivo já existia antes da instalação?
    existed: bool,
    /// data da instalação (texto livre, só para você)
    when: String,
}

#[derive(Debug, PartialEq)]
pub enum Installed {
    /// bloco acrescentado (com backup do original)
    Added,
    /// o bloco já existia: só o caminho foi atualizado, se mudou
    Refreshed,
}

#[derive(Debug, PartialEq)]
pub enum Restored {
    /// o arquivo voltou idêntico ao original (ou foi removido, se não existia)
    Exact,
    /// você editou o arquivo depois da instalação: só o bloco do Nori foi removido
    BlockOnly,
    /// não havia nada do Nori para remover
    Nothing,
}

/// Remove o bloco do Nori (e a linha em branco que a instalação acrescentou antes dele).
pub fn strip_block(text: &str) -> String {
    let Some(b) = text.find(BEGIN) else { return text.to_string() };
    let Some(e_rel) = text[b..].find(END) else { return text.to_string() };
    let mut end = b + e_rel + END.len();
    if text[end..].starts_with('\n') {
        end += 1;
    }
    let mut start = b;
    // a instalação põe uma linha em branco antes do bloco
    if text[..start].ends_with("\n\n") {
        start -= 1;
    }
    format!("{}{}", &text[..start], &text[end..])
}

/// Acrescenta o bloco ao fim do arquivo `conf`, depois de guardar o original em `state` (só se ainda não houver backup).
pub fn install_at(conf: &Path, generated: &Path, state: &Path) -> Result<Installed> {
    std::fs::create_dir_all(state)?;
    let cur = std::fs::read_to_string(conf).ok();
    let blk = block(generated);
    if let Some(t) = &cur {
        if t.contains(BEGIN) {
            // já instalado: atualiza o bloco no lugar (o caminho pode ter mudado)
            let b = t.find(BEGIN).unwrap();
            let e = t[b..].find(END).map(|x| b + x + END.len()).unwrap_or(t.len());
            let mut end = e;
            if t[end..].starts_with('\n') {
                end += 1;
            }
            let new = format!("{}{}{}", &t[..b], blk, &t[end..]);
            if new != *t {
                std::fs::write(conf, new)?;
            }
            return Ok(Installed::Refreshed);
        }
    }
    let manifest = state.join("manifest.json");
    if !manifest.exists() {
        // primeira instalação: guarda o original (ou registra que não existia)
        if let Some(t) = &cur {
            std::fs::write(state.join("tmux.conf.orig"), t)?;
        }
        let m = Manifest { conf: conf.display().to_string(), existed: cur.is_some(), when: crate::lockui::strftime("%F %T") };
        std::fs::write(&manifest, serde_json::to_string_pretty(&m)?)?;
    }
    let mut new = cur.clone().unwrap_or_default();
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    if !new.is_empty() {
        new.push('\n'); // linha em branco antes do bloco
    }
    new.push_str(&blk);
    if let Some(dir) = conf.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(conf, new)?;
    Ok(Installed::Added)
}

/// Devolve o `tmux.conf` ao estado original (ou só tira o bloco, se você editou depois).
pub fn restore_at(conf_hint: &Path, state: &Path) -> Result<Restored> {
    let manifest_path = state.join("manifest.json");
    let m: Option<Manifest> = std::fs::read_to_string(&manifest_path).ok().and_then(|t| serde_json::from_str(&t).ok());
    let conf = m.as_ref().map(|m| PathBuf::from(&m.conf)).unwrap_or_else(|| conf_hint.to_path_buf());
    let Some(cur) = std::fs::read_to_string(&conf).ok() else {
        let _ = std::fs::remove_file(&manifest_path);
        return Ok(Restored::Nothing);
    };
    if !cur.contains(BEGIN) {
        let _ = std::fs::remove_file(&manifest_path);
        return Ok(Restored::Nothing);
    }
    let stripped = strip_block(&cur);
    let result = match &m {
        Some(m) => {
            let orig = std::fs::read_to_string(state.join("tmux.conf.orig")).ok();
            let same = |a: &str, b: &str| a.trim_end_matches('\n') == b.trim_end_matches('\n');
            match (m.existed, orig) {
                (true, Some(o)) if same(&stripped, &o) => {
                    std::fs::write(&conf, o)?; // byte a byte
                    Restored::Exact
                }
                (false, _) if stripped.trim().is_empty() => {
                    std::fs::remove_file(&conf)?; // o arquivo não existia: não deixa um vazio
                    Restored::Exact
                }
                _ => {
                    std::fs::write(&conf, stripped)?;
                    Restored::BlockOnly
                }
            }
        }
        None => {
            std::fs::write(&conf, stripped)?;
            Restored::BlockOnly
        }
    };
    let _ = std::fs::remove_file(&manifest_path);
    // o backup fica guardado com a data, caso você queira conferir
    let orig = state.join("tmux.conf.orig");
    if orig.exists() {
        let _ = std::fs::rename(&orig, state.join(format!("tmux.conf.orig.{}", crate::lockui::strftime("%Y%m%d-%H%M%S"))));
    }
    Ok(result)
}

pub fn is_installed() -> bool {
    std::fs::read_to_string(user_conf()).map(|t| t.contains(BEGIN)).unwrap_or(false)
}

// ───────────────────────── sessão por terminal ─────────────────────────
/// O que o terminal executa quando `tmux.auto_session` está ligado: uma sessão NOVA do tmux só dele, que se destrói quando o terminal fecha.
/// Sem tmux (ou já dentro de um), cai no shell normal: nunca deixa o terminal sem shell.
pub fn shell() -> Result<()> {
    use std::os::unix::process::CommandExt;
    let sh = user_shell().unwrap_or_else(|| "/bin/sh".into());
    if std::env::var_os("TMUX").is_some() || !tmux_present() {
        let e = Command::new(&sh).arg("-l").exec();
        bail!("não consegui abrir o shell {sh}: {e}");
    }
    let name = format!("nori-{}", std::process::id());
    // `;` (como argumento próprio) encadeia comandos do tmux: cria a sessão e já marca "destruir quando ficar sem cliente"
    let e = Command::new("tmux").args(["new-session", "-s", &name, ";", "set-option", "destroy-unattached", "on"]).exec();
    // se o exec falhar, ainda assim entrega um shell
    let e2 = Command::new(&sh).arg("-l").exec();
    bail!("tmux: {e}; shell: {e2}");
}

// ───────────────────────── recarregar nos tmux abertos ─────────────────────────
/// Sockets dos servidores tmux do usuário (`/tmp/tmux-UID/*` ou `$TMUX_TMPDIR`).
pub fn sockets() -> Vec<PathBuf> {
    let uid = unsafe { libc::getuid() };
    let base = std::env::var("TMUX_TMPDIR").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/tmp")).join(format!("tmux-{uid}"));
    std::fs::read_dir(base).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// `source-file` do tema em todos os servidores tmux abertos (só se o bloco do Nori estiver instalado).
pub fn reload_servers() -> usize {
    if !is_installed() || !generated_path().exists() {
        return 0;
    }
    let mut n = 0;
    for sock in sockets() {
        let ok = Command::new("tmux").arg("-S").arg(&sock).arg("source-file").arg(generated_path()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            n += 1;
        }
    }
    n
}

// ───────────────────────── CLI ─────────────────────────
pub fn run_cmd(action: &str) -> Result<()> {
    match action {
        "shell" => shell(),
        "overview" => crate::tmuxview::run(),
        "reload" => {
            println!("recarregado em {} servidor(es) tmux", reload_servers());
            Ok(())
        }
        "install" => {
            if !tmux_present() {
                bail!("o tmux não está instalado (instale o pacote `tmux`)");
            }
            let s = Settings::load()?;
            // gera o tema antes de apontar para ele
            crate::apply::run(&s, false)?;
            let conf = user_conf();
            let r = install_at(&conf, &generated_path(), &backup_dir())?;
            match r {
                Installed::Added => println!("✔ bloco do Nori acrescentado ao FIM de {}\n  backup do original: {}\n  para desfazer: nori tmux restore", conf.display(), backup_dir().display()),
                Installed::Refreshed => println!("✔ {} já tinha o bloco do Nori (atualizado)", conf.display()),
            }
            let n = reload_servers();
            if n > 0 {
                println!("  recarregado em {n} tmux aberto(s)");
            }
            Ok(())
        }
        "restore" | "uninstall" => {
            let r = restore_at(&user_conf(), &backup_dir())?;
            match r {
                Restored::Exact => println!("✔ tmux.conf devolvido ao estado original"),
                Restored::BlockOnly => println!("✔ bloco do Nori removido (você editou o arquivo depois; as suas edições foram mantidas)"),
                Restored::Nothing => println!("nada a desfazer: não há bloco do Nori em {}", user_conf().display()),
            }
            Ok(())
        }
        "status" => {
            let conf = user_conf();
            println!("tmux: {}", if tmux_present() { "instalado" } else { "NÃO instalado" });
            println!("tmux.conf do usuário: {} ({})", conf.display(), if conf.exists() { "existe" } else { "não existe" });
            println!("bloco do Nori: {}", if is_installed() { "instalado" } else { "não instalado" });
            println!("backup do original: {}", if backup_dir().join("manifest.json").exists() { backup_dir().display().to_string() } else { "—".into() });
            println!("tema gerado: {}", if generated_path().exists() { generated_path().display().to_string() } else { "ainda não (rode `nori apply`)".into() });
            let s = Settings::load()?;
            println!("uma sessão por terminal: {}", if s.tmux.auto_session { "ligado" } else { "desligado" });
            Ok(())
        }
        o => bail!("uso: nori tmux install | restore | status | reload | shell | overview (recebi '{o}')"),
    }
    .context("tmux")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nori-tmux-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn instalar_so_acrescenta_no_fim_e_restaurar_devolve_identico() {
        for original in ["set -g mouse on\nbind r source-file ~/.tmux.conf\n", "set -g mouse on\nsem quebra no fim", "", "\n\n# só comentário\n"] {
            let d = tmp("exato");
            let (conf, state) = (d.join("tmux.conf"), d.join("state"));
            if !original.is_empty() {
                std::fs::write(&conf, original).unwrap();
            }
            let gen_path = Path::new("/x/generated/tmux.conf");
            assert_eq!(install_at(&conf, gen_path, &state).unwrap(), Installed::Added);
            let depois = std::fs::read_to_string(&conf).unwrap();
            assert!(depois.starts_with(original), "o original precisa continuar como prefixo: {original:?} -> {depois:?}");
            assert!(depois.ends_with(&block(gen_path)));
            assert_eq!(depois.matches(BEGIN).count(), 1);
            assert_eq!(restore_at(&conf, &state).unwrap(), Restored::Exact, "{original:?}");
            if original.is_empty() {
                assert!(!conf.exists(), "o arquivo não existia: não pode sobrar um vazio");
            } else {
                assert_eq!(std::fs::read_to_string(&conf).unwrap(), original, "byte a byte");
            }
            assert!(!state.join("manifest.json").exists());
        }
    }

    #[test]
    fn reinstalar_nao_duplica_nem_sobrescreve_o_backup() {
        let d = tmp("idem");
        let (conf, state) = (d.join("tmux.conf"), d.join("state"));
        std::fs::write(&conf, "set -g status off\n").unwrap();
        install_at(&conf, Path::new("/a/tmux.conf"), &state).unwrap();
        assert_eq!(install_at(&conf, Path::new("/b/tmux.conf"), &state).unwrap(), Installed::Refreshed);
        let t = std::fs::read_to_string(&conf).unwrap();
        assert_eq!(t.matches(BEGIN).count(), 1);
        assert!(t.contains("source-file -q /b/tmux.conf") && !t.contains("/a/tmux.conf"), "o caminho é atualizado no lugar");
        assert_eq!(std::fs::read_to_string(state.join("tmux.conf.orig")).unwrap(), "set -g status off\n", "o backup continua sendo o original de verdade");
        assert_eq!(restore_at(&conf, &state).unwrap(), Restored::Exact);
        assert_eq!(std::fs::read_to_string(&conf).unwrap(), "set -g status off\n");
    }

    #[test]
    fn edicoes_do_usuario_depois_da_instalacao_sao_preservadas() {
        let d = tmp("edit");
        let (conf, state) = (d.join("tmux.conf"), d.join("state"));
        std::fs::write(&conf, "set -g mouse on\n").unwrap();
        install_at(&conf, Path::new("/g/tmux.conf"), &state).unwrap();
        let mut t = std::fs::read_to_string(&conf).unwrap();
        t.push_str("bind x kill-pane\n"); // você acrescenta uma linha DEPOIS do bloco do Nori
        t = t.replace("set -g mouse on\n", "set -g mouse off\n"); // e muda uma anterior
        std::fs::write(&conf, &t).unwrap();
        assert_eq!(restore_at(&conf, &state).unwrap(), Restored::BlockOnly);
        let r = std::fs::read_to_string(&conf).unwrap();
        assert!(!r.contains(BEGIN) && !r.contains("source-file"));
        assert!(r.contains("mouse off") && r.contains("bind x kill-pane"), "{r:?}");
    }

    #[test]
    fn restaurar_sem_nada_instalado_nao_faz_nada() {
        let d = tmp("nada");
        let (conf, state) = (d.join("tmux.conf"), d.join("state"));
        std::fs::write(&conf, "set -g mouse on\n").unwrap();
        assert_eq!(restore_at(&conf, &state).unwrap(), Restored::Nothing);
        assert_eq!(std::fs::read_to_string(&conf).unwrap(), "set -g mouse on\n");
        assert_eq!(restore_at(&d.join("naoexiste.conf"), &state).unwrap(), Restored::Nothing);
    }

    #[test]
    fn tema_tem_as_cores_e_respeita_as_opcoes() {
        let mut s = Settings::default();
        let mut pal = Palette::new();
        pal.insert("primary".into(), "#112233".into());
        pal.insert("bg".into(), "#000001".into());
        let c = render_conf(&s, &pal);
        assert!(c.contains("#112233") && c.contains("#000001"));
        assert!(c.contains("set-titles on") && c.contains("[#S] #I:#W"));
        assert!(c.contains("status-position bottom") && c.contains('\u{e0b6}'), "pílulas por padrão");
        assert!(!c.contains("mouse on") && !c.contains("mode-keys") && !c.contains("history-limit"), "não liga o que o usuário não pediu");
        s.tmux.style = "classico".into();
        s.tmux.status_position = "top".into();
        s.tmux.mouse = true;
        s.tmux.vi_keys = true;
        s.tmux.history = 50000;
        s.tmux.titles = false;
        let c = render_conf(&s, &pal);
        assert!(c.contains("status-position top") && c.contains("mouse on") && c.contains("mode-keys vi") && c.contains("history-limit 50000"));
        assert!(!c.contains("set-titles") && !c.contains('\u{e0b6}'));
        s.tmux.style = "minimalista".into();
        assert!(render_conf(&s, &pal).contains("status-left \"\""));
    }

    #[test]
    fn remover_bloco_so_tira_as_linhas_do_nori() {
        let t = format!("a\n\n{}b\n", block(Path::new("/g")));
        assert_eq!(strip_block(&t), "a\nb\n");
        assert_eq!(strip_block("sem bloco\n"), "sem bloco\n");
    }
}
