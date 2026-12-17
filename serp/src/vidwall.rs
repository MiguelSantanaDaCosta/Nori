// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Wallpaper animado (mp4/mkv/webm/gif): um `xwinwrap` por monitor, com o `mpv` desenhando dentro, numa janela do tipo
//! "desktop" (fica abaixo de tudo e o bspwm não a gerencia). A paleta (matugen), o bloqueio e as prévias usam um quadro
//! estático extraído do vídeo (`thumb`), então o resto do rice trata o vídeo como uma imagem.
use crate::paths;
use anyhow::{Result, bail};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "gif"];

pub fn is_video(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map(|e| VIDEO_EXTS.contains(&e.to_lowercase().as_str())).unwrap_or(false)
}

fn cache() -> PathBuf {
    paths::cache_dir().join("vidwall")
}

fn pid_file() -> PathBuf {
    let dir = std::env::var("XDG_RUNTIME_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/tmp".into());
    PathBuf::from(dir).join(format!("serp-vidwall{}.pids", std::env::var("DISPLAY").unwrap_or_default().replace([':', '.', '/'], "_")))
}

/// Quadro estático do vídeo (cacheado). Para GIF e vídeos curtos o quadro 0; senão o de 1 s.
pub fn thumb(video: &Path) -> Option<PathBuf> {
    let mut h = DefaultHasher::new();
    (video, std::fs::metadata(video).and_then(|m| m.modified()).ok()).hash(&mut h);
    let out = cache().join(format!("{:016x}.png", h.finish()));
    if out.exists() {
        return Some(out);
    }
    std::fs::create_dir_all(cache()).ok()?;
    for ss in ["1", "0"] {
        let ok = Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-ss", ss, "-i"])
            .arg(video)
            .args(["-frames:v", "1"])
            .arg(&out)
            .stdin(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && out.exists() {
            return Some(out);
        }
    }
    None
}

/// Imagem estática que representa o wallpaper atual: a própria imagem ou o quadro do vídeo.
pub fn still(p: &Path) -> Option<PathBuf> {
    if is_video(p) { thumb(p) } else { p.is_file().then(|| p.to_path_buf()) }
}

/// "1920/344x1080/194+0+0" (saída de `xrandr --listmonitors`) -> (w, h, x, y)
pub fn parse_monitor_geom(tok: &str) -> Option<(u32, u32, i32, i32)> {
    let (size, pos) = tok.split_once('+')?;
    let (w, h) = size.split_once('x')?;
    let w: u32 = w.split('/').next()?.parse().ok()?;
    let h: u32 = h.split('/').next()?.parse().ok()?;
    let mut it = pos.split('+');
    let x: i32 = it.next()?.parse().ok()?;
    let y: i32 = it.next()?.parse().ok()?;
    Some((w, h, x, y))
}

pub fn monitors() -> Vec<(u32, u32, i32, i32)> {
    let out = Command::new("xrandr").arg("--listmonitors").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    out.lines().skip(1).filter_map(|l| l.split_whitespace().nth(2).and_then(parse_monitor_geom)).collect()
}

pub fn running() -> bool {
    stop_candidates().iter().any(|p| alive(*p))
}

fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/cmdline")).map(|c| c.contains("xwinwrap")).unwrap_or(false)
}

fn stop_candidates() -> Vec<u32> {
    std::fs::read_to_string(pid_file()).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
}

pub fn stop() {
    for pid in stop_candidates() {
        if alive(pid) {
            let _ = Command::new("kill").arg(pid.to_string()).status();
        }
    }
    let _ = std::fs::remove_file(pid_file());
}

/// Congela (SIGSTOP) ou retoma (SIGCONT) o vídeo do wallpaper. Durante o deslize de workspaces o vídeo competia com o picom pela
/// GPU e a animação travava; parado, ele mostra o último quadro (ninguém repara em ~300 ms).
pub fn freeze(on: bool) {
    let sig = if on { libc::SIGSTOP } else { libc::SIGCONT };
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(pid) = name.parse::<i32>() else { continue };
        let p = e.path();
        if std::fs::read_to_string(p.join("comm")).map(|c| c.trim() == "mpv").unwrap_or(false) && std::fs::read_to_string(p.join("cmdline")).map(|c| c.contains("-wid")).unwrap_or(false) {
            unsafe {
                libc::kill(pid, sig);
            }
        }
    }
}

/// Congela e agenda a retomada (processo separado: o vídeo nunca fica parado se algo falhar no meio).
pub fn freeze_for(secs: f64) {
    freeze(true);
    let _ = Command::new("setsid").args(["-f", "sh", "-c", &format!("sleep {secs:.2}; pkill -u $(id -u) -CONT -x mpv")]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Argumentos do mpv (um por vez, sem shell). `SERP_VIDWALL_MPV_ARGS` acrescenta/sobrescreve (ex.: `--vo=x11` em X sem GPU).
pub fn mpv_args(video: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["-wid", "WID", "--no-audio", "--loop-file=inf", "--no-osc", "--no-osd-bar", "--no-input-default-bindings", "--no-input-cursor", "--keepaspect=yes", "--panscan=1.0", "--hwdec=auto-safe", "--really-quiet"].iter().map(|s| s.to_string()).collect();
    if let Ok(extra) = std::env::var("SERP_VIDWALL_MPV_ARGS") {
        a.extend(extra.split_whitespace().map(String::from));
    }
    a.push(video.display().to_string());
    a
}

/// Inicia o vídeo como wallpaper em todos os monitores (desacoplado). Para o anterior antes.
pub fn start(video: &Path) -> Result<()> {
    if Command::new("xwinwrap").arg("-h").output().is_err() {
        bail!("xwinwrap não encontrado (pacote xwinwrap-bin): sem ele o vídeo não vira wallpaper");
    }
    stop();
    let mons = monitors();
    let mons = if mons.is_empty() { vec![(1920, 1080, 0, 0)] } else { mons };
    let mut pids = vec![];
    for (w, h, x, y) in mons {
        let child = Command::new("setsid")
            .args(["xwinwrap", "-g", &format!("{w}x{h}+{x}+{y}"), "-ni", "-fdt", "-un", "-s", "-st", "-sp", "-b", "-nf", "--", "mpv"])
            .args(mpv_args(video))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        pids.push(child.id());
    }
    let _ = std::fs::write(pid_file(), pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconhece_videos() {
        assert!(is_video(Path::new("/a/b/chuva.MP4")) && is_video(Path::new("x.gif")) && is_video(Path::new("y.webm")));
        assert!(!is_video(Path::new("foto.png")) && !is_video(Path::new("semextensao")));
    }

    #[test]
    fn geometria_do_xrandr() {
        assert_eq!(parse_monitor_geom("1920/344x1080/194+0+0"), Some((1920, 1080, 0, 0)));
        assert_eq!(parse_monitor_geom("1600/443x900/249+1920+0"), Some((1600, 900, 1920, 0)));
        assert_eq!(parse_monitor_geom("lixo"), None);
    }

    #[test]
    fn mpv_sem_audio_em_loop_e_o_arquivo_por_ultimo() {
        let a = mpv_args(Path::new("/v/a b.mp4"));
        assert!(a.contains(&"--no-audio".to_string()) && a.contains(&"--loop-file=inf".to_string()));
        assert_eq!(a.last().unwrap(), "/v/a b.mp4");
        assert_eq!(a[0], "-wid");
        assert_eq!(a[1], "WID");
    }
}
