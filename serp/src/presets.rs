// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::{config::Settings, paths};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

/// Presets de VISUAL que acompanham o programa (gravados em presets/ se ainda não existirem).
const BUILTIN: &[(&str, &str)] = &[
    ("serpantinum", include_str!("../templates/presets/serpantinum.toml")),
    ("minimal", include_str!("../templates/presets/minimal.toml")),
    ("glass", include_str!("../templates/presets/glass.toml")),
    ("compact-top", include_str!("../templates/presets/compact-top.toml")),
    ("neon", include_str!("../templates/presets/neon.toml")),
    ("retro", include_str!("../templates/presets/retro.toml")),
    ("light", include_str!("../templates/presets/light.toml")),
    ("cyber", include_str!("../templates/presets/cyber.toml")),
    ("pill-bottom", include_str!("../templates/presets/pill-bottom.toml")),
    ("hud", include_str!("../templates/presets/hud.toml")),
];

/// Um item da lista: preset de visual (`NOME.toml`) ou perfil completo (`NOME.full.toml`).
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub name: String,
    /// perfil completo: guarda TODAS as configurações (atalhos, autostart, regras, ícones, wallpaper…)
    pub full: bool,
    pub builtin: bool,
}

impl Info {
    pub fn label(&self) -> String {
        if self.full { format!("{} (completo)", self.name) } else { self.name.clone() }
    }
}

pub fn dir() -> PathBuf {
    paths::root().join("presets")
}

fn is_builtin(name: &str) -> bool {
    BUILTIN.iter().any(|(n, _)| *n == name)
}

fn file(name: &str, full: bool) -> PathBuf {
    dir().join(if full { format!("{name}.full.toml") } else { format!("{name}.toml") })
}

pub fn ensure_builtin() -> Result<()> {
    std::fs::create_dir_all(dir())?;
    for (name, body) in BUILTIN {
        let f = file(name, false);
        if !f.exists() {
            std::fs::write(f, body)?;
        }
    }
    Ok(())
}

pub fn list() -> Vec<Info> {
    let _ = ensure_builtin();
    let mut v: Vec<Info> = std::fs::read_dir(dir())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let f = e.file_name().to_string_lossy().to_string();
                    let stem = f.strip_suffix(".toml")?;
                    let (name, full) = match stem.strip_suffix(".full") {
                        Some(n) => (n.to_string(), true),
                        None => (stem.to_string(), false),
                    };
                    valid_name(&name).ok()?;
                    Some(Info { builtin: !full && is_builtin(&name), name, full })
                })
                .collect()
        })
        .unwrap_or_default();
    // embutidos na ordem de definição, depois os de visual do usuário, depois os perfis completos
    v.sort_by_key(|i| {
        (
            if i.builtin { 0 } else if !i.full { 1 } else { 2 },
            BUILTIN.iter().position(|(b, _)| *b == i.name).unwrap_or(usize::MAX),
            i.name.clone(),
        )
    });
    v
}

pub fn valid_name(name: &str) -> Result<()> {
    if name.is_empty() || name.len() > 40 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        bail!("nome inválido '{name}': use letras, números, '-' e '_' (até 40)");
    }
    Ok(())
}

pub fn read(i: &Info) -> Result<Settings> {
    valid_name(&i.name)?;
    let txt = std::fs::read_to_string(file(&i.name, i.full)).with_context(|| format!("'{}' não encontrado", i.label()))?;
    toml::from_str(&txt).with_context(|| format!("'{}' inválido", i.label()))
}

/// Um preset de visual só mexe no VISUAL; atalhos, apps, autostart, regras, clima e pasta de
/// wallpapers ficam como estão.
pub fn merge(base: &mut Settings, p: &Settings) {
    base.appearance = p.appearance.clone();
    base.bar = p.bar.clone();
    base.launcher = p.launcher.clone();
    base.fonts = p.fonts.clone();
    base.icons = p.icons.clone();
    base.canvas = p.canvas.clone();
    base.motion = p.motion.clone();
    base.theme.matugen = p.theme.matugen;
    base.theme.static_theme = p.theme.static_theme.clone();
    base.theme.mode = p.theme.mode.clone();
    base.theme.scheme = p.theme.scheme.clone();
    base.theme.prefer = p.theme.prefer.clone();
    base.terminal.opacity = p.terminal.opacity;
    base.terminal.blur = p.terminal.blur;
    base.terminal.padding = p.terminal.padding;
}

/// Configurações resultantes de carregar `i`: perfil completo substitui tudo; preset de visual mescla.
pub fn applied(base: &Settings, i: &Info) -> Result<Settings> {
    let p = read(i)?;
    if i.full {
        return Ok(p);
    }
    let mut s = base.clone();
    merge(&mut s, &p);
    Ok(s)
}

/// Caminho do wallpaper guardado num perfil completo (vazio se não houver).
pub fn current_wallpaper() -> String {
    std::fs::read_to_string(paths::wallpaper_state()).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn save(s: &Settings, name: &str, full: bool) -> Result<()> {
    valid_name(name)?;
    if !full && is_builtin(name) {
        bail!("'{name}' é um preset embutido; escolha outro nome");
    }
    std::fs::create_dir_all(dir())?;
    let body = if full {
        let mut v = s.clone();
        v.wallpaper = current_wallpaper();
        toml::to_string_pretty(&v)?
    } else {
        let mut v = Settings::default();
        merge(&mut v, s);
        toml::to_string_pretty(&v)?
    };
    std::fs::write(file(name, full), body)?;
    Ok(())
}

pub fn delete(i: &Info) -> Result<()> {
    valid_name(&i.name)?;
    if i.builtin {
        bail!("'{}' é um preset embutido e não pode ser apagado", i.name);
    }
    std::fs::remove_file(file(&i.name, i.full)).with_context(|| format!("'{}' não encontrado", i.label()))
}
