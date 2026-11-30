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
