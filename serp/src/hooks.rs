// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Ganchos: scripts do usuário executados em eventos. Procura `hooks/<evento>` (arquivo) e
//! `hooks/<evento>.d/*` (pasta), em ordem alfabética; cada um roda desacoplado e com limite de 15 s.
use crate::paths;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub const EVENTS: &[(&str, &str)] = &[
    ("session-start", "o bspwm iniciou (login)"),
    ("apply", "depois de gerar/aplicar as configurações (SERP_PRIMARY = cor de destaque)"),
    ("wallpaper", "o wallpaper mudou (SERP_WALLPAPER = caminho)"),
    ("monitors", "a configuração de monitores mudou"),
    ("night", "o modo noturno foi ligado/desligado manualmente"),
    ("screenshot", "uma captura de tela foi feita"),
    ("recording-start", "a gravação de tela começou"),
    ("recording-stop", "a gravação de tela terminou"),
];

pub fn dir() -> PathBuf {
    paths::root().join("hooks")
}

/// Scripts que responderiam a `event`, na ordem em que rodam.
pub fn scripts(event: &str) -> Vec<PathBuf> {
    let mut v = vec![];
    let single = dir().join(event);
    if single.is_file() {
        v.push(single);
    }
    if let Ok(rd) = std::fs::read_dir(dir().join(format!("{event}.d"))) {
        let mut l: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
        l.sort();
        v.extend(l);
    }
    v
}

fn executable(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

/// Dispara os ganchos do evento. Nunca bloqueia nem falha: erro de um script não afeta o rice.
pub fn run(event: &str, env: &[(&str, String)]) {
    crate::sound::for_hook(event);
    for s in scripts(event) {
        if !executable(&s) {
            continue;
        }
        let mut c = Command::new("timeout");
        c.args(["15"]).arg(&s).env("SERP_EVENT", event).env("SERP_DIR", paths::root());
        for (k, v) in env {
            c.env(k, v);
        }
        let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eventos_conhecidos_e_unicos() {
        let mut n: Vec<&str> = EVENTS.iter().map(|e| e.0).collect();
        n.sort();
        n.dedup();
        assert_eq!(n.len(), EVENTS.len());
    }
}
