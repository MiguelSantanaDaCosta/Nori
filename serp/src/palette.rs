// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::{config::Settings, paths};
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::process::Command;

/// Papéis de cor usados por todos os templates.
pub type Palette = BTreeMap<String, String>;

pub const THEMES: &[&str] = &[
    "catppuccin-mocha",
    "tokyo-night",
    "nord",
    "gruvbox-dark",
    "rose-pine",
    "dracula",
    "everforest",
    "catppuccin-latte",
    "rose-pine-dawn",
    "gruvbox-light",
    "tokyo-night-day",
    "everforest-light",
];

/// Par claro/escuro de um tema embutido (para o atalho de alternar).
pub fn pair(name: &str, light: bool) -> Option<&'static str> {
    const PAIRS: &[(&str, &str)] = &[
        ("catppuccin-mocha", "catppuccin-latte"),
        ("rose-pine", "rose-pine-dawn"),
        ("gruvbox-dark", "gruvbox-light"),
        ("tokyo-night", "tokyo-night-day"),
        ("everforest", "everforest-light"),
    ];
    PAIRS.iter().find(|(d, l)| *d == name || *l == name).map(|(d, l)| if light { *l } else { *d })
}

struct Base {
    bg: &'static str,
    surface: &'static str,
    surface_hi: &'static str,
    surface_hst: &'static str,
    text: &'static str,
    subtext: &'static str,
    outline: &'static str,
    primary: &'static str,
    secondary: &'static str,
    tertiary: &'static str,
    error: &'static str,
}

fn base(name: &str) -> Option<Base> {
    Some(match name {
        "catppuccin-mocha" => Base { bg: "#181825", surface: "#313244", surface_hi: "#45475a", surface_hst: "#585b70", text: "#cdd6f4", subtext: "#a6adc8", outline: "#6c7086", primary: "#cba6f7", secondary: "#89b4fa", tertiary: "#a6e3a1", error: "#f38ba8" },
        "tokyo-night" => Base { bg: "#16161e", surface: "#1a1b26", surface_hi: "#24283b", surface_hst: "#414868", text: "#c0caf5", subtext: "#a9b1d6", outline: "#565f89", primary: "#7aa2f7", secondary: "#bb9af7", tertiary: "#9ece6a", error: "#f7768e" },
        "nord" => Base { bg: "#2e3440", surface: "#3b4252", surface_hi: "#434c5e", surface_hst: "#4c566a", text: "#eceff4", subtext: "#d8dee9", outline: "#7b88a1", primary: "#88c0d0", secondary: "#81a1c1", tertiary: "#a3be8c", error: "#bf616a" },
        "gruvbox-dark" => Base { bg: "#1d2021", surface: "#282828", surface_hi: "#3c3836", surface_hst: "#504945", text: "#ebdbb2", subtext: "#bdae93", outline: "#7c6f64", primary: "#b8bb26", secondary: "#83a598", tertiary: "#fe8019", error: "#fb4934" },
        "rose-pine" => Base { bg: "#191724", surface: "#1f1d2e", surface_hi: "#26233a", surface_hst: "#403d52", text: "#e0def4", subtext: "#908caa", outline: "#6e6a86", primary: "#c4a7e7", secondary: "#9ccfd8", tertiary: "#f6c177", error: "#eb6f92" },
        "dracula" => Base { bg: "#21222c", surface: "#282a36", surface_hi: "#343746", surface_hst: "#44475a", text: "#f8f8f2", subtext: "#bfbfbf", outline: "#6272a4", primary: "#bd93f9", secondary: "#8be9fd", tertiary: "#50fa7b", error: "#ff5555" },
        "everforest" => Base { bg: "#232a2e", surface: "#2d353b", surface_hi: "#343f44", surface_hst: "#3d484d", text: "#d3c6aa", subtext: "#9da9a0", outline: "#7a8478", primary: "#a7c080", secondary: "#7fbbb3", tertiary: "#dbbc7f", error: "#e67e80" },
        "catppuccin-latte" => Base { bg: "#eff1f5", surface: "#e6e9ef", surface_hi: "#ccd0da", surface_hst: "#bcc0cc", text: "#4c4f69", subtext: "#5c5f77", outline: "#8c8fa1", primary: "#8839ef", secondary: "#1e66f5", tertiary: "#40a02b", error: "#d20f39" },
        "rose-pine-dawn" => Base { bg: "#faf4ed", surface: "#fffaf3", surface_hi: "#f2e9e1", surface_hst: "#dfdad9", text: "#575279", subtext: "#797593", outline: "#9893a5", primary: "#907aa9", secondary: "#56949f", tertiary: "#ea9d34", error: "#b4637a" },
        "gruvbox-light" => Base { bg: "#fbf1c7", surface: "#ebdbb2", surface_hi: "#d5c4a1", surface_hst: "#bdae93", text: "#3c3836", subtext: "#504945", outline: "#7c6f64", primary: "#79740e", secondary: "#076678", tertiary: "#af3a03", error: "#9d0006" },
        "tokyo-night-day" => Base { bg: "#e1e2e7", surface: "#d0d5e3", surface_hi: "#c4c8da", surface_hst: "#b4b8cc", text: "#3760bf", subtext: "#4a5a8a", outline: "#848cb5", primary: "#2e7de9", secondary: "#9854f1", tertiary: "#587539", error: "#f52a65" },
        "everforest-light" => Base { bg: "#fdf6e3", surface: "#f4f0d9", surface_hi: "#efebd4", surface_hst: "#e6e2cc", text: "#5c6a72", subtext: "#708089", outline: "#939f91", primary: "#8da101", secondary: "#35a77c", tertiary: "#dfa000", error: "#f85552" },
        _ => return None,
    })
}

pub fn builtin(name: &str) -> Result<Palette> {
    let b = base(name).with_context(|| format!("tema desconhecido: {name}"))?;
    let mut p = Palette::new();
    let mut put = |k: &str, v: &str| {
        p.insert(k.to_string(), v.to_string());
    };
    put("bg", b.bg);
    put("surface", b.surface);
    put("surface_hi", b.surface_hi);
    put("surface_hst", b.surface_hst);
    put("text", b.text);
    put("subtext", b.subtext);
    put("outline", b.outline);
    for (role, c) in [("primary", b.primary), ("secondary", b.secondary), ("tertiary", b.tertiary), ("error", b.error)] {
        put(role, c);
        put(&format!("on_{role}"), b.bg);
        put(&format!("{role}_container"), b.surface_hst);
        put(&format!("on_{role}_container"), c);
    }
    Ok(p)
}

/// Mapa papel-nosso -> papel-matugen.
const MATUGEN_MAP: &[(&str, &str)] = &[
    ("bg", "surface"),
    ("surface", "surface_container"),
    ("surface_hi", "surface_container_high"),
    ("surface_hst", "surface_container_highest"),
    ("text", "on_surface"),
    ("subtext", "on_surface_variant"),
    ("outline", "outline"),
    ("primary", "primary"),
    ("on_primary", "on_primary"),
    ("primary_container", "primary_container"),
    ("on_primary_container", "on_primary_container"),
    ("secondary", "secondary"),
    ("on_secondary", "on_secondary"),
    ("secondary_container", "secondary_container"),
    ("on_secondary_container", "on_secondary_container"),
    ("tertiary", "tertiary"),
    ("on_tertiary", "on_tertiary"),
    ("tertiary_container", "tertiary_container"),
    ("on_tertiary_container", "on_tertiary_container"),
    ("error", "error"),
    ("on_error", "on_error"),
    ("error_container", "error_container"),
    ("on_error_container", "on_error_container"),
];

/// Paleta do matugen com cache por (imagem, data, modo, esquema, cor de origem): repetir um wallpaper é instantâneo e a troca
/// com dissolução pode calcular a paleta enquanto a imagem ainda está sendo preparada.
pub fn from_matugen(image: &str, s: &Settings) -> Result<Palette> {
    use std::hash::{Hash, Hasher};
    let mtime = std::fs::metadata(image).and_then(|m| m.modified()).ok();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (image, mtime, &s.theme.mode, &s.theme.scheme, &s.theme.prefer).hash(&mut h);
    let cache = paths::cache_dir().join("palettes").join(format!("{:016x}.json", h.finish()));
    if let Ok(t) = std::fs::read_to_string(&cache) {
        if let Ok(p) = serde_json::from_str::<Palette>(&t) {
            if !p.is_empty() {
                return Ok(p);
            }
        }
    }
    let p = from_matugen_uncached(image, s)?;
    if let (Some(dir), Ok(j)) = (cache.parent(), serde_json::to_string(&p)) {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&cache, j);
    }
    Ok(p)
}

fn from_matugen_uncached(image: &str, s: &Settings) -> Result<Palette> {
    let out = Command::new("matugen")
        .args(["image", image, "-m", &s.theme.mode, "-t", &s.theme.scheme, "--prefer", &s.theme.prefer, "--dry-run", "--json", "hex"])
        .output()
        .context("não consegui executar o matugen (instalado?)")?;
    if !out.status.success() {
        bail!("matugen falhou: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).context("saída do matugen não é JSON")?;
    let mut p = Palette::new();
    for (ours, theirs) in MATUGEN_MAP {
        let hex = v["colors"][theirs]["default"]["color"].as_str().with_context(|| format!("matugen sem a cor '{theirs}'"))?;
        p.insert((*ours).to_string(), hex.to_string());
    }
    Ok(p)
}

/// Paleta efetiva: matugen (se ligado e houver wallpaper) ou tema embutido.
pub fn resolve(s: &Settings) -> Result<(Palette, String)> {
    resolve_with(s, None)
}

/// Como `resolve`, mas com um wallpaper pendente (ainda não gravado como atual) no lugar do que está em estado.
pub fn resolve_with(s: &Settings, wallpaper: Option<&str>) -> Result<(Palette, String)> {
    if s.theme.matugen {
        let cur = match wallpaper {
            Some(w) => Some(w.to_string()),
            None => std::fs::read_to_string(paths::wallpaper_state()).ok(),
        };
        if let Some(img) = cur {
            // vídeo/GIF: a paleta vem de um quadro do vídeo
            if let Some(still) = crate::vidwall::still(std::path::Path::new(img.trim())) {
                return Ok((from_matugen(&still.display().to_string(), s)?, "matugen".into()));
            }
        }
        // matugen ligado, mas ainda sem wallpaper escolhido: cai no tema embutido
    }
    Ok((builtin(&s.theme.static_theme)?, s.theme.static_theme.clone()))
}

#[cfg(test)]
mod tests_pairs {
    use super::*;

    #[test]
    fn todos_os_temas_existem_e_tem_papeis() {
        for t in THEMES {
            let p = builtin(t).unwrap_or_else(|_| panic!("tema quebrado: {t}"));
            for k in ["bg", "surface", "text", "primary", "on_primary", "error"] {
                assert!(p.contains_key(k), "{t} sem {k}");
            }
        }
    }

    #[test]
    fn pares_claro_escuro() {
        assert_eq!(pair("catppuccin-mocha", true), Some("catppuccin-latte"));
        assert_eq!(pair("catppuccin-latte", false), Some("catppuccin-mocha"));
        assert_eq!(pair("nord", true), None);
        // o claro realmente é claro e o escuro escuro
        for (d, l) in [("catppuccin-mocha", "catppuccin-latte"), ("rose-pine", "rose-pine-dawn"), ("gruvbox-dark", "gruvbox-light"), ("tokyo-night", "tokyo-night-day"), ("everforest", "everforest-light")] {
            assert!(!crate::themes::is_light(&builtin(d).unwrap()), "{d} deveria ser escuro");
            assert!(crate::themes::is_light(&builtin(l).unwrap()), "{l} deveria ser claro");
        }
    }
}
