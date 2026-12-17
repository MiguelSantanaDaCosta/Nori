// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use std::path::PathBuf;

/// Raiz do rice (padrão ~/.config/bspwm-serp, sobrescrevível com SERP_DIR).
pub fn root() -> PathBuf {
    if let Ok(d) = std::env::var("SERP_DIR") {
        return PathBuf::from(d);
    }
    dirs::home_dir().unwrap_or_default().join(".config/bspwm-serp")
}

/// Testes que mudam SERP_DIR (variável de ambiente do processo todo) não podem rodar ao mesmo tempo.
#[cfg(test)]
pub static TEST_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// UID do usuário atual, como texto (para `pgrep -u` / `pkill -u`: nunca sinalizar processos de OUTRO usuário).
pub fn uid() -> String {
    unsafe { libc::getuid() }.to_string()
}

pub fn settings_file() -> PathBuf {
    root().join("settings.toml")
}

/// `serp apply --generate-only`: estado e cache vão para dentro da raiz (nada em ~/.local/state nem ~/.cache).
fn generate_only() -> bool {
    std::env::var_os("SERP_GENERATE_ONLY").is_some()
}

pub fn state_dir() -> PathBuf {
    if generate_only() {
        return root().join(".generate-only/state");
    }
    dirs::home_dir().unwrap_or_default().join(".local/state/bspwm-serp")
}

pub fn cache_dir() -> PathBuf {
    if generate_only() {
        return root().join(".generate-only/cache");
    }
    dirs::home_dir().unwrap_or_default().join(".cache/bspwm-serp")
}

pub fn wallpaper_state() -> PathBuf {
    state_dir().join("wallpaper")
}

/// Expande "~/" no começo.
pub fn expand(s: &str) -> PathBuf {
    if let Some(rest) = s.strip_prefix("~/") {
        return dirs::home_dir().unwrap_or_default().join(rest);
    }
    PathBuf::from(s)
}

/// Comando do ImageMagick: `magick` (v7) ou `convert` (v6, comum no Debian/Ubuntu antigos).
pub fn magick() -> &'static str {
    static M: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let ok = |c: &str| std::process::Command::new(c).arg("-version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if ok("magick") || !ok("convert") { "magick" } else { "convert" }
    })
}
