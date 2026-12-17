// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Autostart e regras por aplicativo: validação, formato de edição e geração de scripts/regras.
use crate::config::{Rule, Settings};
use anyhow::{Result, bail};

fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn valid_class(c: &str) -> bool {
    !c.is_empty() && c.len() <= 60 && c.chars().all(|ch| ch.is_ascii_alphanumeric() || "_.-*:".contains(ch))
}

/// "Classe | 85 | floating | 3"  (opacidade, estado e workspace são opcionais)
pub fn parse_rule(line: &str) -> Result<Rule> {
    let parts: Vec<&str> = line.split('|').map(str::trim).collect();
    let class = parts.first().copied().unwrap_or("");
    if !valid_class(class) {
        bail!("classe inválida '{class}' (use letras, números e _ . - * :) — veja a classe com `xprop WM_CLASS`");
    }
    let mut r = Rule { class: class.to_string(), ..Rule::default() };
    if let Some(o) = parts.get(1).filter(|x| !x.is_empty()) {
        r.opacity = o.trim_end_matches('%').parse().ok().filter(|n| (10..=100).contains(n)).ok_or_else(|| anyhow::anyhow!("opacidade '{o}' deve ser 10-100"))?;
    }
    if let Some(st) = parts.get(2).filter(|x| !x.is_empty()) {
        if !["tiled", "floating", "fullscreen"].contains(st) {
            bail!("estado '{st}' deve ser tiled, floating ou fullscreen");
        }
        r.state = st.to_string();
    }
    if let Some(d) = parts.get(3).filter(|x| !x.is_empty()) {
        if !d.parse::<u32>().map(|n| (1..=10).contains(&n)).unwrap_or(false) {
            bail!("workspace '{d}' deve ser 1-10");
        }
        r.desktop = d.to_string();
    }
    Ok(r)
}

pub fn fmt_rule(r: &Rule) -> String {
    format!("{} | {} | {} | {}", r.class, r.opacity, r.state, r.desktop)
}

pub fn render_autostart(s: &Settings) -> String {
    let mut out = String::from("#!/usr/bin/env bash\n# GERADO pelo serp — apps iniciados com o bspwm (não repete se já estiver rodando)\n");
    for e in s.autostart.iter().filter(|e| e.enabled && !e.cmd.trim().is_empty()) {
        let c = e.cmd.trim();
        out.push_str(&format!("pgrep -f -- {} >/dev/null || {{ {} & }}\n", q(c), c));
    }
    out
}

pub fn render_bspc_rules(s: &Settings) -> String {
    let mut out = String::new();
    for r in s.rules.iter().filter(|r| valid_class(&r.class)) {
        let mut args = vec![format!("state={}", r.state)];
        if !r.desktop.is_empty() {
            args.push(format!("desktop='^{}'", r.desktop));
        }
        out.push_str(&format!("bspc rule -r {c} 2>/dev/null; bspc rule -a {c} {a}\n", c = q(&r.class), a = args.join(" ")));
    }
    out
}

/// Mesmas regras de opacidade por app, no formato antigo (`opacity-rule`) do fork picom-ftlabs.
pub fn render_picom_opacity_legacy(s: &Settings) -> String {
    let items: Vec<String> = s.rules.iter().filter(|r| valid_class(&r.class) && r.opacity < 100).map(|r| format!("\"{}:class_g = '{}'\"", r.opacity, r.class)).collect();
    items.join(", ")
}

pub fn render_picom_rules(s: &Settings) -> String {
    let mut out = String::new();
    for r in s.rules.iter().filter(|r| valid_class(&r.class) && r.opacity < 100) {
        out.push_str(&format!(", {{\n  match = \"class_g = '{}'\";\n  opacity = {:.2};\n}}", r.class, r.opacity as f32 / 100.0));
    }
    out
}
