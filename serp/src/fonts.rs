// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn target() -> PathBuf {
    dirs::home_dir().unwrap_or_default().join(".local/share/fonts/bspwm-serp")
}

/// Onde procurar fontes extras (na ordem).
pub fn sources() -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    vec![crate::paths::root().join("fonts"), home.join(".config/Serpantinum/src/assets/fonts")]
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if matches!(p.extension().and_then(|x| x.to_str()).map(str::to_lowercase).as_deref(), Some("ttf" | "otf" | "ttc")) {
                out.push(p);
            }
        }
    }
}

/// Fontes disponíveis para instalar em `from` (ou na primeira fonte que existir).
pub fn available(from: Option<&Path>) -> Result<(PathBuf, Vec<PathBuf>)> {
    let src = match from {
        Some(p) => p.to_path_buf(),
        None => sources().into_iter().find(|p| p.is_dir()).context("nenhuma pasta de fontes encontrada (use --from DIR ou crie ~/.config/bspwm-serp/fonts)")?,
    };
    let mut files = vec![];
    walk(&src, &mut files);
    if files.is_empty() {
        bail!("nenhuma fonte (.ttf/.otf) em {}", src.display());
    }
    files.sort();
    Ok((src, files))
}

/// Copia as fontes que ainda não estão instaladas e atualiza o cache. Devolve (copiadas, já existiam).
pub fn install(from: Option<&Path>) -> Result<(usize, usize)> {
    let (_, files) = available(from)?;
    let dest = target();
    std::fs::create_dir_all(&dest)?;
    let (mut copied, mut skipped) = (0, 0);
    for f in files {
        let name = f.file_name().context("nome inválido")?;
        let to = dest.join(name);
        let same = std::fs::metadata(&to).and_then(|a| std::fs::metadata(&f).map(|b| a.len() == b.len())).unwrap_or(false);
        if same {
            skipped += 1;
            continue;
        }
        std::fs::copy(&f, &to).with_context(|| format!("copiando {}", f.display()))?;
        copied += 1;
    }
    if copied > 0 {
        let _ = Command::new("fc-cache").arg("-f").arg(&dest).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    Ok((copied, skipped))
}
