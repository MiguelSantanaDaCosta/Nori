// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::{config::Settings, palette, paths, render, txn};
use anyhow::Result;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Só para os testes: força uma falha de recarga em `finish`.
#[cfg(test)]
pub static FAIL_RELOAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct Report {
    pub palette_name: String,
    pub changed: Vec<PathBuf>,
    pub reloaded: Vec<&'static str>,
}

fn running(name: &str) -> bool {
    Command::new("pgrep").args(["-u", &crate::paths::uid(), "-x", name]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn sh(cmd: &str) {
    let _ = sh_ok(cmd);
}

/// Roda o comando e diz se terminou com sucesso.
fn sh_ok(cmd: &str) -> bool {
    Command::new("sh").args(["-c", cmd]).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Inicia em segundo plano; `false` se nem conseguiu iniciar.
fn spawn(cmd: &str) -> bool {
    Command::new("sh").args(["-c", cmd]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

/// Versão do desenho da mascote: some 1 quando o desenho mudar, para os retratos serem refeitos.
const MASCOT_VERSION: u32 = 1;
const PORTRAITS: [(&str, &str, i32); 3] = [("nori-grande.png", "idle", 320), ("nori-grande-sono.png", "sleep", 320), ("nori-grande-brava.png", "angry", 320)];
const ICONS: [(&str, &str, i32); 3] = [("nori.png", "idle", 128), ("nori-sono.png", "sleep", 128), ("nori-brava.png", "angry", 128)];

/// Assinatura do que determina os retratos: versão do desenho + paleta.
pub fn portrait_signature(pal: &palette::Palette) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    MASCOT_VERSION.hash(&mut h);
    let mut kv: Vec<_> = pal.iter().collect();
    kv.sort();
    kv.hash(&mut h);
    format!("{MASCOT_VERSION}-{:016x}", h.finish())
}

/// Refaz os seis PNGs só se a assinatura mudou ou se algum arquivo sumiu (a segunda aplicação idêntica não os toca).
pub fn render_portraits(pal: &palette::Palette) {
    let dir = paths::root().join("generated");
    let sig_file = dir.join(".mascot-sig");
    let sig = portrait_signature(pal);
    let all_there = PORTRAITS.iter().chain(ICONS.iter()).all(|(f, _, _)| dir.join(f).exists());
    if all_there && std::fs::read_to_string(&sig_file).map(|t| t.trim() == sig).unwrap_or(false) {
        return;
    }
    let col = crate::lockui::mascot::Colors::tema(&|k| pal.get(k).cloned());
    let mut ok = true;
    for (file, mood, size) in PORTRAITS {
        ok &= crate::lockui::mascot::Iguana::render_portrait(&dir.join(file), &col, size, mood).is_ok();
    }
    for (file, mood, size) in ICONS {
        ok &= crate::lockui::mascot::Iguana::render_icon(&dir.join(file), &col, size, mood).is_ok();
    }
    if ok {
        let _ = std::fs::write(sig_file, sig);
    }
}

/// Gera todos os arquivos e, se `reload` e houver uma sessão bspwm, recarrega o que mudou.
/// Plano de aplicação: tudo o que um `apply` vai gravar, calculado SEM escrever nada em configs (a única escrita é o cache de paletas do
/// matugen, que é derivado e descartável). Auditoria dos helpers de preparação: `perf::effective_settings` e `schedule::overlay` só lêem;
/// `palette::resolve_with` só grava o cache; `render::render_all` só lê modelos e o fastfetch.user.jsonc.
pub struct Plan {
    pub eff: Settings,
    pub pal: palette::Palette,
    pub name: String,
    pub files: Vec<(PathBuf, String)>,
    pub palette_json: (PathBuf, String),
}

/// `wallpaper`: wallpaper PENDENTE (ainda não gravado como atual) — a paleta do matugen sai dele.
pub fn plan(s: &Settings, wallpaper: Option<&str>) -> Result<Plan> {
    // o perfil de desempenho entra só aqui, por cima das configurações (o settings.toml fica intacto)
    let mut eff = crate::perf::effective_settings(s);
    crate::schedule::overlay(&mut eff);
    let wall = wallpaper.map(|w| std::fs::canonicalize(paths::expand(w)).map(|p| p.display().to_string()).unwrap_or_else(|_| w.to_string()));
    let (pal, name) = palette::resolve_with(&eff, wall.as_deref())?;
    let files = render::render_all(&eff, &pal)?;
    let pjs = serde_json::to_string_pretty(&serde_json::json!({ "name": name, "colors": pal }))?;
    Ok(Plan { eff, pal, name, files, palette_json: (paths::root().join("generated/palette.json"), pjs) })
}

impl Plan {
    /// Operações de arquivo, na ordem de publicação (palette.json por último entre os gerados).
    pub fn ops(&self) -> Vec<txn::FileOp> {
        let mut v: Vec<txn::FileOp> = self.files.iter().map(|(p, c)| txn::FileOp { path: p.clone(), content: c.clone().into_bytes() }).collect();
        v.push(txn::FileOp { path: self.palette_json.0.clone(), content: self.palette_json.1.clone().into_bytes() });
        v
    }
}

pub fn recover_root() -> PathBuf {
    paths::root().join("backups")
}

pub fn run(s: &Settings, reload: bool) -> Result<Report> {
    run_with(s, reload, false)
}

/// `soft` = troca de wallpaper com dissolução: as bordas do bspwm são animadas por fora e o dunst recarrega sem reiniciar
/// (nada some nem pisca enquanto a imagem se dissolve).
pub fn run_with(s: &Settings, reload: bool, soft: bool) -> Result<Report> {
    let plan = plan(s, None)?;
    let published = txn::publish(&txn::RealIo, &plan.ops(), &recover_root())?;
    let (rep, failures) = finish(&plan, published.changed, reload, soft);
    for f in failures {
        eprintln!("aviso: {f}");
    }
    Ok(rep)
}

/// Depois de PUBLICAR: integrações (sons embutidos, retratos, temas dos apps) e recarga dos serviços. Nada aqui altera os arquivos já
/// publicados, então pode ser repetido (`:reload` na TUI) sem reaplicar o que já foi concluído. Devolve o relatório e as falhas.
pub fn finish(plan: &Plan, changed: Vec<PathBuf>, reload: bool, soft: bool) -> (Report, Vec<String>) {
    let s = &plan.eff;
    let mut failures: Vec<String> = vec![];
    #[cfg(test)]
    if FAIL_RELOAD.load(std::sync::atomic::Ordering::SeqCst) {
        failures.push("recarga simulada falhou".into());
    }
    for sub in ["rofi", "dunst", "generated"] {
        let _ = std::fs::create_dir_all(paths::root().join(sub));
    }
    // sons embutidos (sintetizados): gravados se ainda não existirem
    crate::sound::ensure_builtin();
    // avatar da Nori (notificações / login): refeito quando o tema muda (ou falta algum arquivo), não a cada apply
    render_portraits(&plan.pal);
    let mut changed = changed;
    let mut rep = Report { palette_name: plan.name.clone(), changed: changed.clone(), reloaded: vec![] };
    // nvim / VS Code / Qt / GTK: arquivos nas ferramentas e claro/escuro (nunca recarrega processos)
    if std::env::var_os("SERP_NO_THEMES").is_none() {
        rep.reloaded.extend(crate::themes::install(s, &plan.pal));
    }
    // nunca mexe em processos fora de uma sessão bspwm (ex.: você testando no Hyprland)
    // SERP_NO_RELOAD=1: nunca recarrega nada (testes e scripts); fora de uma sessão bspwm também não
    if !reload || std::env::var_os("SERP_NO_RELOAD").is_some() || !running("bspwm") {
        return (rep, failures);
    }
    // serviços em segundo plano conforme as configurações
    if s.clipboard.enabled {
        crate::clip::start();
    } else if crate::clip::running() {
        crate::clip::stop();
    }
    if s.battery.warn {
        crate::battery::start();
    } else if crate::battery::running() {
        crate::battery::stop();
    }
    // equalizador: se estava ligado no logout, sobe de novo (em segundo plano: a espera pelo PipeWire não trava o apply)
    if crate::eq::load().enabled && crate::eq::chain_pid().is_none() {
        if let Ok(exe) = std::fs::canonicalize("/proc/self/exe") {
            let _ = Command::new("setsid").arg("-f").arg(exe).args(["audio", "eq", "restore"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        }
    }
    if s.schedule.enabled {
        crate::schedule::start();
    } else if crate::schedule::running() {
        crate::schedule::stop();
    }
    if s.display.hotplug {
        crate::display::start_watch();
    } else if crate::display::watch_running() {
        crate::display::stop_watch();
    }
    // marcador dos menus de contexto (só faz sentido com o picom v13 e o menu roll ligado)
    if s.appearance.animations && s.motion.menu_roll && crate::picomx::detect() == crate::picomx::Flavor::Stock {
        crate::menutag::start();
    } else if crate::menutag::running() {
        crate::menutag::stop();
    }
    crate::barfs::start();
    if s.theme.slideshow || crate::picker::read_playlist().active {
        start_slideshow();
    } else if slideshow_running() {
        stop_slideshow();
    }
    changed.sort();
    let touched = |suffix: &str| changed.iter().any(|p| p.ends_with(suffix));
    let root = paths::root();
    let r = root.display();

    if touched("generated/bspwm.sh") && !soft {
        if sh_ok(&format!("bash {r}/generated/bspwm.sh")) {
            rep.reloaded.push("bspwm");
        } else {
            failures.push("bspwm: generated/bspwm.sh terminou com erro".into());
        }
    }
    if touched("sxhkd/sxhkdrc") {
        sh("pkill -u $(id -u) -USR1 -x sxhkd");
        rep.reloaded.push("sxhkd");
    }
    if touched("picom/picom.conf") {
        sh("pkill -u $(id -u) -x picom");
        if spawn(&format!("sleep 0.3; picom --config {r}/picom/picom.conf -b")) {
            rep.reloaded.push("picom");
        } else {
            failures.push("picom: não consegui iniciar".into());
        }
    }
    if touched("dunst/dunstrc") {
        if soft && Command::new("dunstctl").args(["reload", &format!("{r}/dunst/dunstrc")]).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false) {
            rep.reloaded.push("dunst");
        } else {
            sh("pkill -u $(id -u) -x dunst");
            if spawn(&format!("dunst -conf {r}/dunst/dunstrc")) {
                rep.reloaded.push("dunst");
            } else {
                failures.push("dunst: não consegui iniciar".into());
            }
        }
    }
    if touched("eww/eww.yuck") || touched("eww/vars.scss") {
        // troca de wallpaper (só as cores mudaram): recarrega o CSS da barra no lugar, sem fechá-la; se falhar, o bar.sh refaz tudo.
        // bar.sh decide o que abrir (barra e/ou canvas) conforme as configurações
        let only_colors = soft && !touched("eww/eww.yuck");
        let ok = only_colors
            && Command::new("eww").args(["-c", &format!("{r}/eww"), "reload"]).env("XDG_SESSION_TYPE", "x11").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if ok || spawn(&format!("{r}/scripts/bar.sh")) {
            rep.reloaded.push("barra");
        } else {
            failures.push("barra: não consegui iniciar scripts/bar.sh".into());
        }
    }
    if touched("generated/redshift.conf") {
        crate::night::restart(s);
        rep.reloaded.push("modo noturno");
    }
    if touched("generated/tmux.conf") {
        let n = crate::tmuxcfg::reload_servers();
        if n > 0 {
            rep.reloaded.push("tmux");
        }
    }
    if touched("generated/kitty-colors.conf") {
        sh("pkill -u $(id -u) -USR1 -x kitty");
        rep.reloaded.push("kitty");
    }
    if touched("generated/ghostty-colors") {
        sh("pkill -u $(id -u) -USR2 -x ghostty");
        rep.reloaded.push("ghostty");
    }
    (rep, failures)
}

fn hex3(h: &str) -> [f64; 3] {
    let h = h.trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(128) as f64;
    [p(0), p(2), p(4)]
}

/// Cor intermediária entre duas "#rrggbb" (t de 0 a 1).
pub fn mix_hex(a: &str, b: &str, t: f64) -> String {
    let (x, y) = (hex3(a), hex3(b));
    let c = |i: usize| (x[i] + (y[i] - x[i]) * t.clamp(0.0, 1.0)).round() as u8;
    format!("#{:02x}{:02x}{:02x}", c(0), c(1), c(2))
}

/// Cores de borda do bspwm (nome da opção, chave da paleta): as mesmas do `bspwm.sh.tpl`.
const BORDERS: [(&str, &str); 4] = [("focused_border_color", "primary"), ("active_border_color", "outline"), ("normal_border_color", "surface_hi"), ("presel_feedback_color", "tertiary")];

fn old_palette() -> Option<palette::Palette> {
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(paths::root().join("generated/palette.json")).ok()?).ok()?;
    serde_json::from_value(j["colors"].clone()).ok()
}

/// Troca o wallpaper como uma coisa só: a imagem se dissolve, a paleta nova (matugen, em paralelo e com cache) entra no meio da
/// dissolução e as bordas do bspwm acompanham. Sem bspwm, sem fade ligado ou com vídeo/GIF, cai na troca direta de antes.
pub fn change_wallpaper(s: &Settings, file: &str) -> Result<Report> {
    let old = std::fs::read_to_string(paths::wallpaper_state()).ok().map(|t| PathBuf::from(t.trim()));
    let f = std::fs::canonicalize(paths::expand(file)).map_err(|e| anyhow::anyhow!("arquivo não encontrado: {file} ({e})"))?;
    crate::hooks::run("wallpaper", &[("SERP_WALLPAPER", f.display().to_string())]);
    std::fs::create_dir_all(paths::state_dir())?;
    std::fs::write(paths::wallpaper_state(), f.display().to_string())?;
    let can_fade = s.theme.wallpaper_fade
        && running("bspwm")
        && std::env::var_os("SERP_NO_RELOAD").is_none()
        && !crate::vidwall::is_video(&f)
        && old.as_ref().is_some_and(|o| o.exists() && !crate::vidwall::is_video(o) && *o != f);
    if !can_fade {
        if running("bspwm") {
            show_wallpaper(&f);
        }
        return run(s, true);
    }
    let old = old.unwrap();
    let old_pal = old_palette();
    let s_pal = s.clone();
    let mut pal_job = Some(std::thread::spawn(move || palette::resolve(&s_pal).map(|(p, _)| p)));
    let mut new_pal: Option<palette::Palette> = None;
    let mut applying: Option<std::thread::JoinHandle<Result<Report>>> = None;
    let mut ready_at = 0.0f64;
    let mut last_step = -1.0f64;
    let r = crate::wallfx::crossfade(&old, &f, s.theme.wallpaper_fade_ms, &mut |e| {
        if new_pal.is_none() && pal_job.as_ref().is_some_and(|j| j.is_finished()) {
            new_pal = pal_job.take().and_then(|j| j.join().ok()).and_then(|r| r.ok());
            ready_at = e;
        }
        let Some(np) = &new_pal else { return };
        // bordas: interpolam da paleta antiga para a nova ao longo do resto da dissolução
        if let Some(op) = &old_pal {
            let k = if ready_at >= 1.0 { 1.0 } else { ((e - ready_at) / (1.0 - ready_at)).clamp(0.0, 1.0) };
            if (k - last_step).abs() >= 0.06 || (k >= 1.0 && last_step < 1.0) {
                last_step = k;
                for (opt, key) in BORDERS {
                    if let (Some(a), Some(b)) = (op.get(key), np.get(key)) {
                        let _ = Command::new("bspc").args(["config", opt, &mix_hex(a, b, k)]).status();
                    }
                }
            }
        }
        // o resto (barra, dunst, kitty, GTK…) entra quando a imagem já passou de um terço
        if applying.is_none() && e >= 0.35 {
            let s2 = s.clone();
            applying = Some(std::thread::spawn(move || run_with(&s2, true, true)));
        }
    });
    if let Err(e) = r {
        // não deu para dissolver (imagem ilegível, X indisponível…): troca direta
        eprintln!("dissolução: {e:#}");
        show_wallpaper(&f);
    }
    let rep = match applying.take() {
        Some(h) => h.join().map_err(|_| anyhow::anyhow!("falha ao aplicar as cores"))??,
        None => run_with(s, true, true)?,
    };
    // garante as bordas exatas no fim
    sh(&format!("bash {}/generated/bspwm.sh", paths::root().display()));
    Ok(rep)
}

/// Guarda o wallpaper como atual e, numa sessão bspwm, aplica com feh.
pub fn set_wallpaper(file: &str) -> Result<PathBuf> {
    let f = std::fs::canonicalize(paths::expand(file)).map_err(|e| anyhow::anyhow!("arquivo não encontrado: {file} ({e})"))?;
    crate::hooks::run("wallpaper", &[("SERP_WALLPAPER", f.display().to_string())]);
    std::fs::create_dir_all(paths::state_dir())?;
    std::fs::write(paths::wallpaper_state(), f.display().to_string())?;
    if running("bspwm") {
        show_wallpaper(&f);
    }
    Ok(f)
}

/// Reaplica o último wallpaper (só em sessão bspwm).
pub fn restore_wallpaper() {
    if !running("bspwm") {
        return;
    }
    if let Ok(f) = std::fs::read_to_string(paths::wallpaper_state()) {
        show_wallpaper(std::path::Path::new(f.trim()));
    }
}

/// Imagem: feh. Vídeo/GIF: quadro estático por baixo (feh) + o vídeo por cima (xwinwrap + mpv).
fn show_wallpaper(f: &std::path::Path) {
    let still = Settings::load().map(|s| crate::perf::still_video(&crate::perf::effective(&s))).unwrap_or(false);
    if crate::vidwall::is_video(f) && still {
        // perfis bateria/apresentação: só o quadro estático, sem decodificar vídeo
        crate::vidwall::stop();
        if let Some(t) = crate::vidwall::thumb(f) {
            let _ = Command::new("feh").args(["--no-fehbg", "--bg-fill"]).arg(&t).status();
        }
    } else if crate::vidwall::is_video(f) {
        if let Some(t) = crate::vidwall::thumb(f) {
            let _ = Command::new("feh").args(["--no-fehbg", "--bg-fill"]).arg(&t).status();
        }
        if let Err(e) = crate::vidwall::start(f) {
            eprintln!("wallpaper animado: {e}");
        }
    } else {
        crate::vidwall::stop();
        let _ = Command::new("feh").args(["--no-fehbg", "--bg-fill"]).arg(f).status();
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
    Command::new("pgrep").args(["-u", &crate::paths::uid(), "-f", "serp wallpaper daemon"]).stdout(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Inicia o slideshow em segundo plano (desacoplado), se ainda não estiver rodando.
pub fn start_slideshow() {
    if slideshow_running() {
        return;
    }
    if let Ok(exe) = std::fs::canonicalize("/proc/self/exe") {
        let _ = Command::new("setsid").arg("-f").arg(exe).args(["wallpaper", "daemon"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

pub fn stop_slideshow() {
    sh("pkill -u $(id -u) -f 'serp wallpaper daemon'");
}

/// Laço do slideshow e da playlist: relê as configurações a cada 15 s e sai quando os dois estiverem desligados.
/// A playlist (`:playlist` no seletor) tem prioridade: segue a ordem dos marcados (ou sorteia, no modo shuffle).
pub fn slideshow_loop() -> Result<()> {
    let mut elapsed = 0u64;
    loop {
        std::thread::sleep(std::time::Duration::from_secs(15));
        elapsed += 15;
        let s = Settings::load()?;
        let mut pl = crate::picker::read_playlist();
        if pl.active && !pl.items.is_empty() {
            if elapsed >= pl.minutes.max(1) as u64 * 60 {
                elapsed = 0;
                let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize).unwrap_or(0);
                let i = if pl.shuffle { n % pl.items.len() } else { pl.idx % pl.items.len() };
                pl.idx = i + 1;
                crate::picker::write_playlist(&pl);
                let _ = change_wallpaper(&s, &pl.items[i]);
            }
            continue;
        }
        if !s.theme.slideshow {
            return Ok(());
        }
        if elapsed >= s.theme.slideshow_min.max(1) as u64 * 60 {
            elapsed = 0;
            if let Ok(f) = random_wallpaper(&s) {
                let _ = change_wallpaper(&s, &f.display().to_string());
            }
        }
    }
}

#[cfg(test)]
mod portrait_tests {
    use super::*;

    fn mtimes(d: &std::path::Path) -> Vec<std::time::SystemTime> {
        PORTRAITS.iter().chain(ICONS.iter()).map(|(f, _, _)| std::fs::metadata(d.join(f)).unwrap().modified().unwrap()).collect()
    }

    #[test]
    fn retratos_so_sao_refeitos_quando_precisa() {
        let _g = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("nori-portrait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("generated")).unwrap();
        unsafe { std::env::set_var("SERP_DIR", &d) };
        let mut pal = palette::Palette::new();
        pal.insert("primary".into(), "#dac66f".into());
        pal.insert("bg".into(), "#222017".into());
        render_portraits(&pal);
        let g = d.join("generated");
        let m1 = mtimes(&g);
        std::thread::sleep(std::time::Duration::from_millis(30));
        render_portraits(&pal);
        assert_eq!(m1, mtimes(&g), "segunda aplicação idêntica: conteúdo e mtime iguais");
        // arquivo ausente é recuperado
        std::fs::remove_file(g.join("nori-sono.png")).unwrap();
        render_portraits(&pal);
        assert!(g.join("nori-sono.png").exists());
        // mudança real de paleta atualiza
        let m2 = mtimes(&g);
        std::thread::sleep(std::time::Duration::from_millis(30));
        pal.insert("primary".into(), "#112233".into());
        render_portraits(&pal);
        assert_ne!(m2, mtimes(&g));
        let _ = std::fs::remove_dir_all(&d);
    }
}
