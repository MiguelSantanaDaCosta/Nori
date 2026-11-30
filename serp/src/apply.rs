use crate::{config::Settings, palette, paths, render};
use anyhow::Result;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub struct Report {
    pub palette_name: String,
    pub changed: Vec<PathBuf>,
    pub reloaded: Vec<&'static str>,
}

fn running(name: &str) -> bool {
    Command::new("pgrep").args(["-x", name]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn sh(cmd: &str) {
    let _ = Command::new("sh").args(["-c", cmd]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

fn spawn(cmd: &str) {
    let _ = Command::new("sh").args(["-c", cmd]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Gera todos os arquivos e, se `reload` e houver uma sessão bspwm, recarrega o que mudou.
pub fn run(s: &Settings, reload: bool) -> Result<Report> {
    let (pal, name) = palette::resolve(s)?;
    let files = render::render_all(s, &pal)?;
    let mut changed = render::write_all(files)?;
    let pj = paths::root().join("generated/palette.json");
    std::fs::create_dir_all(pj.parent().unwrap())?;
    let pjs = serde_json::to_string_pretty(&serde_json::json!({ "name": name, "colors": pal }))?;
    if std::fs::read_to_string(&pj).map(|o| o != pjs).unwrap_or(true) {
        std::fs::write(&pj, pjs)?;
    }
    for sub in ["rofi", "dunst", "generated"] {
        let _ = std::fs::create_dir_all(paths::root().join(sub));
    }

    let mut rep = Report { palette_name: name, changed: changed.clone(), reloaded: vec![] };
    // nvim / VS Code / Qt / GTK: arquivos nas ferramentas e claro/escuro (nunca recarrega processos)
    if std::env::var_os("SERP_NO_THEMES").is_none() {
        rep.reloaded.extend(crate::themes::install(s, &pal));
    }
    // nunca mexe em processos fora de uma sessão bspwm (ex.: você testando no Hyprland)
    // SERP_NO_RELOAD=1: nunca recarrega nada (testes e scripts); fora de uma sessão bspwm também não
    if !reload || std::env::var_os("SERP_NO_RELOAD").is_some() || !running("bspwm") {
        return Ok(rep);
    }
    // serviços em segundo plano conforme as configurações
    if s.clipboard.enabled {
        crate::clip::start();
    } else if crate::clip::running() {
        crate::clip::stop();
    }
    if s.display.hotplug {
        crate::display::start_watch();
    } else if crate::display::watch_running() {
        crate::display::stop_watch();
    }
    if s.theme.slideshow {
        start_slideshow();
    } else if slideshow_running() {
        stop_slideshow();
    }
    changed.sort();
    let touched = |suffix: &str| changed.iter().any(|p| p.ends_with(suffix));
    let root = paths::root();
    let r = root.display();

    if touched("generated/bspwm.sh") {
        sh(&format!("bash {r}/generated/bspwm.sh"));
        rep.reloaded.push("bspwm");
    }
    if touched("sxhkd/sxhkdrc") {
        sh("pkill -USR1 -x sxhkd");
        rep.reloaded.push("sxhkd");
    }
    if touched("picom/picom.conf") {
        sh("pkill -x picom");
        spawn(&format!("sleep 0.3; picom --config {r}/picom/picom.conf -b"));
        rep.reloaded.push("picom");
    }
    if touched("dunst/dunstrc") {
        sh("pkill -x dunst");
        spawn(&format!("dunst -conf {r}/dunst/dunstrc"));
        rep.reloaded.push("dunst");
    }
    if touched("eww/eww.yuck") || touched("eww/vars.scss") {
        // bar.sh decide o que abrir (barra e/ou canvas) conforme as configurações
        spawn(&format!("{r}/scripts/bar.sh"));
        rep.reloaded.push("barra");
    }
    if touched("generated/redshift.conf") {
        crate::night::restart(s);
        rep.reloaded.push("modo noturno");
    }
    if touched("generated/kitty-colors.conf") {
        sh("pkill -USR1 -x kitty");
        rep.reloaded.push("kitty");
    }
    if touched("generated/ghostty-colors") {
        sh("pkill -USR2 -x ghostty");
        rep.reloaded.push("ghostty");
    }
    Ok(rep)
}

/// Guarda o wallpaper como atual e, numa sessão bspwm, aplica com feh.
pub fn set_wallpaper(file: &str) -> Result<PathBuf> {
    let f = std::fs::canonicalize(paths::expand(file)).map_err(|e| anyhow::anyhow!("arquivo não encontrado: {file} ({e})"))?;
    std::fs::create_dir_all(paths::state_dir())?;
    std::fs::write(paths::wallpaper_state(), f.display().to_string())?;
    if running("bspwm") {
        let _ = Command::new("feh").args(["--no-fehbg", "--bg-fill"]).arg(&f).status();
    }
    Ok(f)
}

/// Reaplica o último wallpaper (só em sessão bspwm).
pub fn restore_wallpaper() {
    if !running("bspwm") {
        return;
    }
    if let Ok(f) = std::fs::read_to_string(paths::wallpaper_state()) {
        let _ = Command::new("feh").args(["--no-fehbg", "--bg-fill", f.trim()]).status();
    }
}

pub fn list_images(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| matches!(p.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("jpg" | "jpeg" | "png" | "webp")))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Sorteia um wallpaper da pasta, evitando repetir o atual quando há mais de um.
pub fn random_wallpaper(s: &Settings) -> Result<PathBuf> {
    let dir = paths::expand(&s.theme.wallpaper_dir);
    let imgs = list_images(&dir);
    if imgs.is_empty() {
        anyhow::bail!("nenhuma imagem em {}", dir.display());
    }
    let current = std::fs::read_to_string(paths::wallpaper_state()).unwrap_or_default();
    let pool: Vec<&PathBuf> = imgs.iter().filter(|p| imgs.len() < 2 || p.display().to_string() != current.trim()).collect();
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize ^ d.as_secs() as usize).unwrap_or(0);
    Ok(pool[n % pool.len()].clone())
}

pub fn slideshow_running() -> bool {
    Command::new("pgrep").args(["-f", "serp wallpaper daemon"]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Inicia o slideshow em segundo plano (desacoplado), se ainda não estiver rodando.
pub fn start_slideshow() {
    if slideshow_running() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new("setsid").arg("-f").arg(exe).args(["wallpaper", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

pub fn stop_slideshow() {
    sh("pkill -f 'serp wallpaper daemon'");
}

/// Laço do slideshow: relê as configurações a cada 15 s e sai quando for desligado.
pub fn slideshow_loop() -> Result<()> {
    let mut elapsed = 0u64;
    loop {
        std::thread::sleep(std::time::Duration::from_secs(15));
        elapsed += 15;
        let s = Settings::load()?;
        if !s.theme.slideshow {
            return Ok(());
        }
        if elapsed >= s.theme.slideshow_min.max(1) as u64 * 60 {
            elapsed = 0;
            if let Ok(f) = random_wallpaper(&s) {
                set_wallpaper(&f.display().to_string())?;
                let _ = run(&s, true);
            }
        }
    }
}
