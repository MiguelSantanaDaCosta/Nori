// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! `serp doctor` (diagnóstico), `serp safe-boot` (recuperação do settings.toml no login)
//! e `serp export/import` (levar o rice para outra máquina).
use crate::{backup, config::Settings, paths};
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

fn which(bin: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(bin).is_file()))
}

fn running(name: &str) -> bool {
    Command::new("pgrep").args(["-x", name]).output().map(|o| o.status.success()).unwrap_or(false)
}

fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

#[derive(Default)]
struct Rep {
    fail: u32,
    warn: u32,
}

impl Rep {
    fn ok(&self, m: &str) {
        println!("  \x1b[32m✔\x1b[0m {m}");
    }
    fn bad(&mut self, m: &str, fix: &str) {
        self.fail += 1;
        println!("  \x1b[31m✘\x1b[0m {m}\n      → {fix}");
    }
    fn warn(&mut self, m: &str, fix: &str) {
        self.warn += 1;
        println!("  \x1b[33m!\x1b[0m {m}\n      → {fix}");
    }
}

/// Binários que o rice usa: (nome, obrigatório, para quê)
const BINS: &[(&str, bool, &str)] = &[
    ("bspwm", true, "gerenciador de janelas"),
    ("bspc", true, "controle do bspwm"),
    ("sxhkd", true, "atalhos de teclado"),
    ("picom", true, "transparência, blur e animações"),
    ("eww", true, "barra e widgets"),
    ("rofi", true, "launcher e menus"),
    ("dunst", true, "notificações"),
    ("xrandr", true, "monitores"),
    ("xprop", true, "deslize de workspace"),
    ("xclip", true, "histórico da área de transferência"),
    ("matugen", false, "cores a partir do wallpaper"),
    ("feh", false, "wallpaper"),
    ("redshift", false, "modo noturno"),
    ("playerctl", false, "controles de mídia"),
    ("wpctl", false, "volume (ou pactl)"),
    ("brightnessctl", false, "brilho"),
    ("nmcli", false, "rede"),
    ("bluetoothctl", false, "bluetooth"),
    ("i3lock", false, "tela de bloqueio"),
    ("xss-lock", false, "bloqueio automático"),
    ("python3", true, "overlay de captura de tela"),
    ("maim", false, "capturas de tela"),
    ("satty", false, "editor de capturas (anotar)"),
    ("zbarimg", false, "leitor de QR code na captura"),
    ("gpu-screen-recorder", false, "gravação de tela (senão usa ffmpeg)"),
    ("ffmpeg", false, "gravação de tela alternativa e miniaturas"),
    ("magick", false, "prévias de fontes / imagens"),
    ("xdotool", false, "automação de janelas"),
    ("git", false, "módulo de git da barra"),
    ("docker", false, "módulo de containers (ou podman)"),
    ("ss", false, "módulo de portas abertas"),
    ("lsblk", false, "módulo de discos"),
    ("udisksctl", false, "montar/ejetar discos"),
    ("gsettings", false, "proxy e tema claro/escuro do sistema"),
];

pub fn doctor() -> Result<()> {
    let mut r = Rep::default();
    let root = paths::root();

    println!("Configuração");
    match std::fs::read_to_string(paths::settings_file()) {
        Ok(t) => match toml::from_str::<Settings>(&t) {
            Ok(_) => r.ok("settings.toml válido"),
            Err(e) => r.bad(&format!("settings.toml inválido: {e}"), "rode `serp safe-boot` (restaura o último backup bom)"),
        },
        Err(_) => r.warn("settings.toml não existe (valores padrão)", "rode `serp apply` para criar"),
    }
    let n = backup::list().len();
    r.ok(&format!("{n} backup(s) automático(s)"));

    println!("Programas");
    for (b, req, why) in BINS {
        if which(b) {
            r.ok(&format!("{b}"));
        } else if *req {
            r.bad(&format!("{b} não encontrado ({why})"), &format!("instale o pacote que fornece `{b}`"));
        } else {
            r.warn(&format!("{b} não encontrado ({why})"), "opcional: o recurso fica indisponível");
        }
    }
    if which("ghostty") || which("kitty") || which("alacritty") || which("xterm") {
        r.ok("terminal encontrado");
    } else {
        r.bad("nenhum terminal (ghostty/kitty/alacritty/xterm)", "instale um terminal");
    }

    if which("python3") {
        let gtk = Command::new("python3").args(["-c", "import gi; gi.require_version('Gtk','3.0'); import cairo"]).output().map(|o| o.status.success()).unwrap_or(false);
        if gtk { r.ok("python3 com GTK3 + cairo (overlay de captura)") } else { r.bad("python3 sem GTK3/cairo (o overlay de captura não abre)", "instale python-gobject e python-cairo") }
    }

    match crate::picomx::detect() {
        crate::picomx::Flavor::Stock => r.ok("picom oficial (v12+): animações por Bézier, deslize de workspace e regras completas"),
        crate::picomx::Flavor::FtLabs => r.warn(
            "picom-ftlabs (fork): sem `rules:`, sem deslize de workspace, sem curvas; só mola + fade",
            "para o conjunto completo: sudo pacman -S picom  (o pacman vai oferecer trocar o picom-ftlabs-git)",
        ),
    }

    println!("Arquivos");
    let rc = root.join("bspwm/bspwmrc");
    if !rc.exists() {
        r.bad("bspwm/bspwmrc ausente", "reinstale o rice");
    } else if !is_exec(&rc) {
        r.bad("bspwmrc sem permissão de execução (o bspwm sobe sem nada)", &format!("chmod +x {}", rc.display()));
    } else {
        r.ok("bspwmrc executável");
    }
    if let Ok(rd) = std::fs::read_dir(root.join("scripts")) {
        let bad: Vec<String> = rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "sh") && !is_exec(&e.path())).map(|e| e.file_name().to_string_lossy().to_string()).collect();
        if bad.is_empty() {
            r.ok("scripts executáveis");
        } else {
            r.bad(&format!("scripts sem execução: {}", bad.join(", ")), &format!("chmod +x {}/scripts/*.sh", root.display()));
        }
    }
    if is_exec(&root.join("bin/serp")) {
        r.ok("bin/serp presente");
    } else {
        r.bad("bin/serp ausente (o bspwmrc depende dele)", "compile: cd serp && cargo build --release e copie para bin/serp");
    }
    for f in ["scripts/shot_overlay.py", "sxhkd/sxhkdrc", "picom/picom.conf", "dunst/dunstrc", "rofi/launcher.rasi"] {
        if root.join(f).exists() {
            r.ok(f);
        } else {
            r.warn(&format!("{f} ainda não foi gerado"), "rode `serp apply`");
        }
    }
    let hooks: Vec<_> = crate::hooks::EVENTS.iter().flat_map(|(e, _)| crate::hooks::scripts(e)).filter(|p| !is_exec(p)).collect();
    for h in hooks {
        r.warn(&format!("hook sem execução (ignorado): {}", h.display()), &format!("chmod +x {}", h.display()));
    }

    println!("Sessão");
    if running("bspwm") {
        for p in ["sxhkd", "picom", "dunst", "eww"] {
            if running(p) {
                r.ok(&format!("{p} rodando"));
            } else {
                r.bad(&format!("{p} não está rodando"), "Super+Shift+R recarrega; veja os logs abaixo");
            }
        }
    } else {
        println!("  (bspwm não está rodando: checagem de processos ignorada)");
    }
    let log = paths::cache_dir().join("serp.log");
    if let Ok(t) = std::fs::read_to_string(&log) {
        let errs: Vec<&str> = t.lines().filter(|l| l.to_lowercase().contains("error")).collect();
        if !errs.is_empty() {
            r.warn(&format!("{} erro(s) em {}; último: {}", errs.len(), log.display(), errs.last().unwrap()), "leia o log");
        }
    }

    println!("\n{} falha(s), {} aviso(s)", r.fail, r.warn);
    if r.fail > 0 {
        std::process::exit(1);
    }
    Ok(())
}

/// Chamado no início do bspwmrc: se o settings.toml estiver quebrado, guarda uma cópia do arquivo
/// ruim, restaura o backup válido mais recente (ou volta ao padrão) e avisa. Nunca falha.
pub fn safe_boot() -> Result<()> {
    let f = paths::settings_file();
    let Ok(txt) = std::fs::read_to_string(&f) else { return Ok(()) };
    if toml::from_str::<Settings>(&txt).is_ok() {
        println!("settings.toml ok");
        return Ok(());
    }
    let broken = paths::root().join(format!("settings.quebrado-{}.toml", backup::now()));
    let _ = std::fs::copy(&f, &broken);
    let msg = match backup::list().into_iter().find(|b| backup::read(b).is_ok()) {
        Some(b) => {
            let _ = std::fs::copy(&b.path, &f);
            format!("settings.toml estava inválido; restaurei o backup de há {}. Cópia do arquivo ruim: {}", backup::age(b.ts), broken.display())
        }
        None => {
            let _ = std::fs::remove_file(&f);
            format!("settings.toml estava inválido e não há backup; voltei ao padrão. Cópia do arquivo ruim: {}", broken.display())
        }
    };
    println!("{msg}");
    let _ = Command::new("notify-send").args(["-u", "critical", "serp: configuração recuperada", &msg]).spawn();
    Ok(())
}

/// Pacote portátil: settings + hooks + presets do usuário. Wallpapers não entram (podem ser enormes).
pub fn export(out: &str) -> Result<()> {
    let root = paths::root();
    let items: Vec<&str> = ["settings.toml", "hooks", "presets"].into_iter().filter(|i| root.join(i).exists()).collect();
    if items.is_empty() {
        bail!("nada para exportar");
    }
    let st = Command::new("tar").arg("-czf").arg(out).arg("-C").arg(&root).args(&items).status().context("tar não encontrado")?;
    if !st.success() {
        bail!("tar falhou");
    }
    println!("exportado: {out}  ({})", items.join(", "));
    Ok(())
}

pub fn import(file: &str) -> Result<()> {
    let root = paths::root();
    // valida o conteúdo ANTES de extrair: só caminhos esperados e sem '..'
    let list = Command::new("tar").args(["-tzf", file]).output().context("tar não encontrado")?;
    if !list.status.success() {
        bail!("arquivo ilegível: {file}");
    }
    for l in String::from_utf8_lossy(&list.stdout).lines() {
        let ok_start = ["settings.toml", "hooks", "presets"].iter().any(|p| l == *p || l.starts_with(&format!("{p}/")));
        if l.starts_with('/') || l.split('/').any(|c| c == "..") || !ok_start {
            bail!("pacote com caminho inesperado: {l}");
        }
    }
    // guarda o estado atual antes de sobrescrever
    if let Ok(cur) = std::fs::read_to_string(paths::settings_file()) {
        backup::snapshot_before(&format!("{cur}\n# importado\n"));
    }
    std::fs::create_dir_all(&root)?;
    let st = Command::new("tar").args(["-xzf", file, "--no-same-owner", "-C"]).arg(&root).status()?;
    if !st.success() {
        bail!("extração falhou");
    }
    toml::from_str::<Settings>(&std::fs::read_to_string(paths::settings_file()).unwrap_or_default()).context("settings.toml importado é inválido (use `serp backup restore 1`)")?;
    println!("importado em {}", root.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_acha_sh() {
        assert!(which("sh"));
        assert!(!which("nao-existe-xyz"));
    }
}

// ───────────────────────── serp doctor --perf ─────────────────────────

struct Proc {
    pid: u32,
    name: String,
    cmd: String,
    rss_kb: u64,
    ticks: u64,
}

fn read_procs() -> Vec<Proc> {
    let root = paths::root().to_string_lossy().to_string();
    // processos do rice por nome (o resto entra se o comando citar a pasta do rice)
    const NAMES: &[&str] = &[
        "bspwm", "sxhkd", "picom", "eww", "dunst", "redshift", "xclip", "xss-lock", "feh", "serp", "polkit-gnome-au",
        "nm-applet", "gpu-screen-rec", "satty", "ffmpeg", "unclutter", "rofi",
    ];
    let mut v = vec![];
    let Ok(rd) = std::fs::read_dir("/proc") else { return v };
    for e in rd.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        let p = e.path();
        let Ok(stat) = std::fs::read_to_string(p.join("stat")) else { continue };
        // campo 2 é "(comm)" e pode ter espaços: corta pelo último ')'
        let (Some(a), Some(b)) = (stat.find('('), stat.rfind(')')) else { continue };
        let name = stat[a + 1..b].to_string();
        let f: Vec<&str> = stat[b + 2..].split_whitespace().collect();
        let ticks = f.get(11).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0) + f.get(12).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let cmd = std::fs::read_to_string(p.join("cmdline")).unwrap_or_default().replace('\0', " ").trim().to_string();
        if !(NAMES.contains(&name.as_str()) || cmd.contains(&root)) || name == "serp" && cmd.contains("doctor") {
            continue;
        }
        let rss_kb = std::fs::read_to_string(p.join("status"))
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
            .unwrap_or(0);
        v.push(Proc { pid, name, cmd, rss_kb, ticks });
    }
    v
}

/// Mede por `secs` segundos e lista os processos do rice, os mais caros primeiro.
pub fn perf(secs: u64) -> Result<()> {
    let hz = 100.0_f64; // CLK_TCK padrão no Linux
    let a = read_procs();
    std::thread::sleep(std::time::Duration::from_secs(secs.max(1)));
    let b = read_procs();
    let mut rows: Vec<(f64, &Proc)> = b
        .iter()
        .map(|p| {
            let before = a.iter().find(|q| q.pid == p.pid).map(|q| q.ticks).unwrap_or(p.ticks);
            (p.ticks.saturating_sub(before) as f64 / hz / secs.max(1) as f64 * 100.0, p)
        })
        .collect();
    rows.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap().then(y.1.rss_kb.cmp(&x.1.rss_kb)));
    println!("Consumo do rice (média de {secs}s)\n");
    println!("{:>7} {:>9}  {:>6}  {}", "CPU %", "RAM (MB)", "PID", "processo");
    let (mut cpu, mut ram) = (0.0, 0u64);
    for (c, p) in &rows {
        cpu += c;
        ram += p.rss_kb;
        let shown = if p.cmd.is_empty() { p.name.clone() } else { p.cmd.chars().take(60).collect() };
        println!("{:>7.1} {:>9.1}  {:>6}  {}", c, p.rss_kb as f64 / 1024.0, p.pid, shown);
    }
    println!("{:>7.1} {:>9.1}  {:>6}  TOTAL ({} processos)", cpu, ram as f64 / 1024.0, "", rows.len());
    println!("\nPor RAM, os maiores:");
    let mut by_ram: Vec<&Proc> = b.iter().collect();
    by_ram.sort_by(|x, y| y.rss_kb.cmp(&x.rss_kb));
    for p in by_ram.iter().take(3) {
        println!("  {:>7.1} MB  {}", p.rss_kb as f64 / 1024.0, p.name);
    }
    if rows.is_empty() {
        println!("(nenhum processo do rice encontrado: rode dentro da sessão bspwm)");
    }
    Ok(())
}
