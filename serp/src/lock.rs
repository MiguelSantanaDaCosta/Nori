// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Bloqueio de tela temático (i3lock-color): wallpaper desfocado e escurecido, relógio, data e anel com as cores da paleta.
//! `serp lock` roda o i3lock em primeiro plano (o `xss-lock` precisa disso). Sem i3lock-color, o `lock.sh` cai na cor sólida.
use crate::{config::Settings, palette::Palette, paths};
use anyhow::{Context, Result, bail};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// "#cba6f7" + alfa 0-255 -> "cba6f7ff" (formato rrggbbaa do i3lock)
pub fn rgba(hex: &str, alpha: u8) -> String {
    let h = hex.trim_start_matches('#');
    let h = if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) { h.to_lowercase() } else { "808080".into() };
    format!("{h}{alpha:02x}")
}

/// "Screen 0: minimum 320 x 200, current 3520 x 1080, maximum 16384 x 16384" -> (3520, 1080)
pub fn parse_screen(xrandr: &str) -> Option<(u32, u32)> {
    let rest = xrandr.split("current ").nth(1)?;
    let (w, rest) = rest.split_once(" x ")?;
    let h = rest.split(|c: char| !c.is_ascii_digit()).next()?;
    Some((w.trim().parse().ok()?, h.parse().ok()?))
}

pub fn screen_size() -> (u32, u32) {
    let out = Command::new("xrandr").arg("--current").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    parse_screen(&out).unwrap_or((1920, 1080))
}

/// Imagem do fundo: o wallpaper atual (ou o quadro do vídeo) preenchendo a tela, desfocado e escurecido. Cacheada.
pub fn background(s: &Settings, size: (u32, u32)) -> Option<PathBuf> {
    if s.lock.source != "wallpaper" {
        return None;
    }
    let cur = std::fs::read_to_string(paths::wallpaper_state()).ok()?;
    let src = crate::vidwall::still(Path::new(cur.trim()))?;
    let mut h = DefaultHasher::new();
    (&src, std::fs::metadata(&src).and_then(|m| m.modified()).ok(), size, s.lock.blur, s.lock.dim).hash(&mut h);
    let dir = paths::cache_dir().join("lock");
    let out = dir.join(format!("{:016x}.png", h.finish()));
    if out.exists() {
        return Some(out);
    }
    std::fs::create_dir_all(&dir).ok()?;
    // limpa fundos antigos (um por combinação de wallpaper/tamanho/ajuste): guarda só os 4 mais recentes
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut v: Vec<_> = rd.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
        v.sort();
        for (_, p) in v.iter().rev().skip(3) {
            let _ = std::fs::remove_file(p);
        }
    }
    let geo = format!("{}x{}", size.0, size.1);
    let mut cmd = Command::new(paths::magick());
    cmd.arg(format!("{}[0]", src.display())).args(["-resize", &format!("{geo}^"), "-gravity", "center", "-extent", &geo]);
    if s.lock.blur > 0 {
        cmd.args(["-blur", &format!("0x{}", s.lock.blur)]);
    }
    if s.lock.dim > 0 {
        cmd.args(["-fill", "black", "-colorize", &format!("{}%", s.lock.dim.min(90))]);
    }
    cmd.arg(&out);
    let ok = cmd.stdin(Stdio::null()).stderr(Stdio::null()).status().map(|st| st.success()).unwrap_or(false);
    (ok && out.exists()).then_some(out)
}

/// Formato da data: "terça, 15 de dezembro" só se o idioma do ambiente for português (senão misturaria "15 de December").
pub fn date_format(lang: &str) -> &'static str {
    if lang.to_lowercase().starts_with("pt") { "--date-str=%A, %d de %B" } else { "--date-str=%A, %d %B" }
}

/// O i3lock instalado é o i3lock-color? (o i3lock simples, comum no Debian/Fedora, não entende relógio, anel nem --fill)
pub fn is_color() -> bool {
    static C: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *C.get_or_init(|| Command::new("i3lock").arg("--version").output().map(|o| String::from_utf8_lossy(&o.stderr).to_string() + &String::from_utf8_lossy(&o.stdout)).map(|t| t.contains(".c.") || t.to_lowercase().contains("color")).unwrap_or(true))
}

/// Argumentos do i3lock simples: fundo (cor sólida ou a imagem do wallpaper, que já vem do tamanho da tela) e nada mais.
pub fn plain_args(pal: &Palette, image: Option<&Path>) -> Vec<String> {
    let bg = pal.get("bg").map(String::as_str).unwrap_or("#181825").trim_start_matches('#').to_string();
    let mut a: Vec<String> = vec!["--nofork".into(), "--ignore-empty-password".into(), format!("--color={bg}")];
    if let Some(p) = image.filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("png"))) {
        a.push(format!("--image={}", p.display()));
    }
    a
}

pub fn args(s: &Settings, pal: &Palette, image: Option<&Path>) -> Vec<String> {
    if is_color() { color_args(s, pal, image) } else { plain_args(pal, image) }
}

/// Argumentos do i3lock-color. Puro (sem tocar no sistema): `image` já vem resolvida.
pub fn color_args(s: &Settings, pal: &Palette, image: Option<&Path>) -> Vec<String> {
    let c = |k: &str| pal.get(k).map(String::as_str).unwrap_or("#808080");
    let l = &s.lock;
    let mut a: Vec<String> = vec!["--nofork".into(), "--ignore-empty-password".into(), "--pointer=default".into()];
    match image {
        Some(p) => {
            a.push(format!("--image={}", p.display()));
            a.push("--fill".into());
        }
        None => a.push(format!("--color={}", rgba(c("bg"), 255))),
    }
    let font = &s.fonts.ui;
    if l.clock {
        a.extend(["--clock".into(), "--time-str=%H:%M".into(), format!("--time-color={}", rgba(c("text"), 255)), format!("--time-font={font}"), format!("--time-size={}", l.time_size)]);
        if l.date {
            let lang = std::env::var("LC_TIME").or_else(|_| std::env::var("LC_ALL")).or_else(|_| std::env::var("LANG")).unwrap_or_default();
            a.extend([date_format(&lang).into(), format!("--date-color={}", rgba(c("subtext"), 255)), format!("--date-font={font}"), format!("--date-size={}", (l.time_size / 3).max(12))]);
        } else {
            a.push("--date-str=".into());
        }
    }
    if l.ring {
        a.extend([
            "--indicator".into(),
            format!("--radius={}", l.ring_radius),
            "--ring-width=7".into(),
            format!("--inside-color={}", rgba(c("bg"), 0x99)),
            format!("--ring-color={}", rgba(c("primary"), 0xff)),
            format!("--insidever-color={}", rgba(c("bg"), 0x99)),
            format!("--ringver-color={}", rgba(c("secondary"), 0xff)),
            format!("--insidewrong-color={}", rgba(c("bg"), 0x99)),
            format!("--ringwrong-color={}", rgba(c("error"), 0xff)),
            format!("--keyhl-color={}", rgba(c("tertiary"), 0xff)),
            format!("--bshl-color={}", rgba(c("error"), 0xff)),
            format!("--line-color={}", rgba(c("bg"), 0)),
            format!("--separator-color={}", rgba(c("bg"), 0)),
            format!("--verif-color={}", rgba(c("text"), 0xff)),
            format!("--wrong-color={}", rgba(c("error"), 0xff)),
            format!("--layout-color={}", rgba(c("subtext"), 0xff)),
            "--verif-text=verificando…".into(),
            "--wrong-text=senha errada".into(),
            "--noinput-text=".into(),
            "--lock-text=bloqueando…".into(),
            "--lockfailed-text=falha ao bloquear".into(),
        ]);
    } else {
        a.push("--no-unlock-indicator".into());
    }
    a
}

pub fn ui_opts(s: &Settings, pal: &Palette, img: Option<&Path>, kill_pid: Option<u32>) -> crate::lockui::Opts {
    crate::lockui::Opts {
        bg: img.map(Path::to_path_buf),
        pal: pal.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        font: s.fonts.ui.clone(),
        time_size: (s.lock.time_size * 3) as f64,
        clock: s.lock.clock,
        date: s.lock.date,
        mascot: s.lock.mascot,
        mascot_scale: s.lock.mascot_scale as f64,
        mascot_colors: s.lock.mascot_colors.clone(),
        screen_off: s.lock.screen_off,
        fade_ms: if s.lock.fade { s.lock.fade_ms as f64 } else { 0.0 },
        kill_pid,
        demo: false,
        demo_seconds: 0.0,
        demo_typed: 0,
        moods: s.lock.moods,
        sleep_after: s.lock.sleep_after,
        media: s.lock.media,
        notif_count: s.lock.notif_count,
        demo_mood: None,
    }
}

/// Tela própria (módulo `lockui`, tudo em Rust): o i3lock "de cobertura" aparece na hora e segura o bloqueio; a tela própria
/// sobe por cima, captura o teclado e só então derruba a cobertura. Se algo falhar (erro OU pânico), o bloqueio NUNCA fica
/// aberto: a cobertura continua, ou um i3lock novo é aberto (plano B).
/// `xss-lock -l` entrega um fd (XSS_SLEEP_LOCK_FD) que segura a suspensão até o bloqueio estar de pé: fecha-se depois da captura do teclado.
pub fn release_sleep_lock() {
    if let Some(fd) = std::env::var("XSS_SLEEP_LOCK_FD").ok().and_then(|v| v.parse::<i32>().ok()).filter(|f| *f > 2) {
        unsafe {
            libc::close(fd);
        }
        unsafe { std::env::remove_var("XSS_SLEEP_LOCK_FD") };
    }
    // avisa o lock.sh: a tela está protegida, ele já pode soltar a cópia dele do descritor
    if let Some(p) = std::env::var_os("NORI_LOCK_READY") {
        let _ = std::fs::write(p, b"ok");
    }
}

/// Impede que os filhos (i3lock, lock-pam) herdem o fd do xss-lock.
fn sleep_lock_cloexec() {
    if let Some(fd) = std::env::var("XSS_SLEEP_LOCK_FD").ok().and_then(|v| v.parse::<i32>().ok()).filter(|f| *f > 2) {
        unsafe {
            let fl = libc::fcntl(fd, libc::F_GETFD);
            if fl >= 0 {
                libc::fcntl(fd, libc::F_SETFD, fl | libc::FD_CLOEXEC);
            }
        }
    }
}

/// Sem core dump nem leitura da memória por outros processos (a senha digitada passa por aqui).
pub fn harden() {
    unsafe {
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        let z = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &z);
    }
}

fn run_serp(s: &Settings, pal: &Palette, img: Option<&Path>) -> Result<()> {
    // cobertura: só o fundo, sem relógio nem anel (a tela própria desenha tudo)
    harden();
    sleep_lock_cloexec();
    let mut plain = s.clone();
    plain.lock.clock = false;
    plain.lock.ring = false;
    // com fade, a cobertura (que aparece de uma vez) ficaria por cima do desktop e estragaria a dissolução: a tela própria sobe
    // primeiro e captura o teclado na hora; sem fade, a cobertura segura o bloqueio durante a subida (mais seguro)
    let mut cover = if s.lock.fade { None } else { Some(Command::new("i3lock").args(args(&plain, pal, img)).spawn().context("i3lock não encontrado")?) };
    let opts = ui_opts(s, pal, img, cover.as_ref().map(|c| c.id()));
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::lockui::run(&opts)));
    match res {
        Ok(Ok(())) => {
            if let Some(c) = &mut cover {
                let _ = c.kill(); // já foi encerrada pela tela própria; garante
                let _ = c.wait();
            }
            Ok(())
        }
        other => {
            let why = match other {
                Ok(Err(e)) => format!("{e:#}"),
                Err(_) => "erro interno".to_string(),
                Ok(Ok(())) => unreachable!(),
            };
            eprintln!("serp lock: tela própria falhou: {why}");
            let _ = Command::new("notify-send").args(["-a", "serp", "Bloqueio simples", "A tela de bloqueio própria falhou; usando o i3lock (digite a senha e Enter)."]).status();
            if let Some(c) = cover.as_mut().and_then(|c| matches!(c.try_wait(), Ok(None)).then_some(c)) {
                release_sleep_lock(); // a cobertura já protege a tela
                c.wait()?; // a cobertura ainda está de pé: ela é o bloqueio
            } else {
                // a cobertura já tinha caído: abre um i3lock completo agora
                let mut c = Command::new("i3lock").args(args(s, pal, img)).spawn().context("i3lock não encontrado")?;
                std::thread::sleep(std::time::Duration::from_millis(400));
                if matches!(c.try_wait(), Ok(None)) {
                    release_sleep_lock();
                }
                let st = c.wait()?;
                if !st.success() {
                    bail!("i3lock saiu com erro ({st})");
                }
            }
            Ok(())
        }
    }
}

pub fn run(s: &Settings, print_only: bool) -> Result<()> {
    let (pal, _) = crate::palette::resolve(s)?;
    let img = background(s, screen_size());
    let a = args(s, &pal, img.as_deref());
    if print_only {
        println!("i3lock {}", a.join(" "));
        return Ok(());
    }
    if s.lock.engine == "serp" {
        return run_serp(s, &pal, img.as_deref());
    }
    let st = Command::new("i3lock").args(&a).status().context("i3lock não encontrado")?;
    if !st.success() {
        bail!("i3lock saiu com erro ({st})");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal() -> Palette {
        let mut p = Palette::new();
        for (k, v) in [("bg", "#181825"), ("text", "#cdd6f4"), ("subtext", "#a6adc8"), ("primary", "#cba6f7"), ("secondary", "#89b4fa"), ("tertiary", "#a6e3a1"), ("error", "#f38ba8")] {
            p.insert(k.into(), v.into());
        }
        p
    }

    #[test]
    fn cor_com_alfa() {
        assert_eq!(rgba("#CBA6F7", 255), "cba6f7ff");
        assert_eq!(rgba("#181825", 0x99), "18182599");
        assert_eq!(rgba("lixo", 255), "808080ff");
    }

    #[test]
    fn tamanho_da_tela_do_xrandr() {
        assert_eq!(parse_screen("Screen 0: minimum 320 x 200, current 3520 x 1080, maximum 16384 x 16384"), Some((3520, 1080)));
        assert_eq!(parse_screen("nada"), None);
    }

    #[test]
    fn data_so_em_portugues_quando_o_idioma_e_portugues() {
        assert_eq!(date_format("pt_BR.UTF-8"), "--date-str=%A, %d de %B");
        assert_eq!(date_format("en_US.UTF-8"), "--date-str=%A, %d %B");
        assert_eq!(date_format(""), "--date-str=%A, %d %B");
    }

    #[test]
    fn argumentos_com_imagem_relogio_e_anel() {
        let s = Settings::default();
        let a = color_args(&s, &pal(), Some(Path::new("/c/fundo.png")));
        assert!(a.contains(&"--nofork".to_string()), "o xss-lock exige primeiro plano");
        assert!(a.contains(&"--image=/c/fundo.png".to_string()) && a.contains(&"--fill".to_string()));
        assert!(a.contains(&"--clock".to_string()) && a.contains(&"--indicator".to_string()));
        assert!(a.contains(&"--ring-color=cba6f7ff".to_string()) && a.contains(&"--ringwrong-color=f38ba8ff".to_string()));
        assert!(a.iter().any(|x| x.starts_with("--time-font=")));
    }

    #[test]
    fn sem_imagem_usa_cor_e_sem_anel_some_o_indicador() {
        let mut s = Settings::default();
        s.lock.ring = false;
        s.lock.date = false;
        let a = color_args(&s, &pal(), None);
        assert!(a.contains(&"--color=181825ff".to_string()) && !a.iter().any(|x| x.starts_with("--image")));
        assert!(a.contains(&"--no-unlock-indicator".to_string()) && !a.contains(&"--indicator".to_string()));
        assert!(a.contains(&"--date-str=".to_string()), "sem data: texto vazio");
    }

    #[test]
    fn i3lock_simples_recebe_so_o_basico() {
        let a = plain_args(&pal(), Some(Path::new("/c/fundo.png")));
        assert!(a.contains(&"--nofork".to_string()) && a.contains(&"--image=/c/fundo.png".to_string()));
        assert!(a.iter().any(|x| x.starts_with("--color=") && !x.contains('#')));
        assert!(!a.iter().any(|x| x.starts_with("--clock") || x == "--fill" || x == "--indicator"), "{a:?}");
        // imagem que não é PNG: o i3lock simples só lê PNG, então fica a cor sólida
        assert!(!plain_args(&pal(), Some(Path::new("/c/fundo.jpg"))).iter().any(|x| x.starts_with("--image")));
    }
}
