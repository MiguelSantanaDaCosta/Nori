// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Qual picom está instalado? O `rules:` e os scripts de animação (`animations = ({ triggers = ... })`)
//! só existem no picom v12+ (`extra/picom`). O fork `picom-ftlabs-git` não os entende e IGNORA a
//! configuração em silêncio; por isso o serp gera um arquivo diferente para cada um.
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flavor {
    /// picom v12/v13 do yshui: `rules:` + scripts de animação
    Stock,
    /// fork FT-Labs: opções antigas (`shadow-exclude`, `inactive-opacity`…) e animações próprias
    FtLabs,
}

impl Flavor {
    pub fn name(self) -> &'static str {
        match self {
            Flavor::Stock => "picom v13 (yshui)",
            Flavor::FtLabs => "picom-ftlabs (fork)",
        }
    }
}

/// Decide pelo texto de `picom --help` (o fork tem opções `--animation-stiffness*` que o original não tem).
pub fn classify(help: &str) -> Flavor {
    if help.contains("--animation-stiffness") || help.contains("--animation-for-open-window") {
        Flavor::FtLabs
    } else {
        Flavor::Stock
    }
}

/// `SERP_PICOM_FLAVOR=stock|ftlabs` força (testes); senão pergunta ao binário. Sem picom instalado: Stock.
pub fn detect() -> Flavor {
    match std::env::var("SERP_PICOM_FLAVOR").as_deref() {
        Ok("stock") => return Flavor::Stock,
        Ok("ftlabs") => return Flavor::FtLabs,
        _ => {}
    }
    let bin = std::env::var("SERP_PICOM_BIN").unwrap_or_else(|_| "picom".into());
    Command::new(bin)
        .arg("--help")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| classify(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(Flavor::Stock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconhece_o_fork() {
        assert_eq!(classify("  --animation-stiffness-in-tag  Animation speed in current tag"), Flavor::FtLabs);
        assert_eq!(classify("Usage: picom [options]\n --backend  Specify backend"), Flavor::Stock);
        assert_eq!(classify(""), Flavor::Stock);
    }
}
