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

pub fn settings_file() -> PathBuf {
    root().join("settings.toml")
}

pub fn state_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".local/state/bspwm-serp")
}

pub fn cache_dir() -> PathBuf {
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
