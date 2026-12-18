// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Backups automáticos do settings.toml: toda gravação que muda o arquivo guarda a versão anterior.
use crate::{config::Settings, paths};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const KEEP: usize = 40;

pub fn dir() -> PathBuf {
    paths::root().join("backups")
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Clone, Debug)]
pub struct Backup {
    pub ts: u64,
    pub path: PathBuf,
}

/// Mais recente primeiro.
pub fn list() -> Vec<Backup> {
    let mut v: Vec<Backup> = std::fs::read_dir(dir())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    let ts = n.strip_prefix("settings-")?.strip_suffix(".toml")?.parse().ok()?;
                    Some(Backup { ts, path: e.path() })
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.ts.cmp(&a.ts));
    v
}

/// Chamado ANTES de sobrescrever o settings.toml: guarda o conteúdo atual se for diferente do novo. A cópia é relida para conferir;
/// se não puder ser feita, devolve erro (o salvamento NÃO segue sem backup). `Ok(None)` = nada a guardar.
pub fn snapshot_checked(new_text: &str) -> Result<Option<PathBuf>> {
    let cur = paths::settings_file();
    let old = match std::fs::read(&cur) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("lendo {} para o backup", cur.display())),
    };
    if old == new_text.as_bytes() || old.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(None);
    }
    // não duplica se o último backup já é idêntico
    if list().first().and_then(|b| std::fs::read(&b.path).ok()).as_deref() == Some(old.as_slice()) {
        return Ok(None);
    }
    std::fs::create_dir_all(dir()).with_context(|| format!("criando {}", dir().display()))?;
    let mut ts = now();
    while dir().join(format!("settings-{ts}.toml")).exists() {
        ts += 1;
    }
    let dest = dir().join(format!("settings-{ts}.toml"));
    std::fs::write(&dest, &old).with_context(|| format!("gravando o backup {}", dest.display()))?;
    if std::fs::read(&dest).ok().as_deref() != Some(old.as_slice()) {
        let _ = std::fs::remove_file(&dest);
        bail!("o backup {} não confere com o original", dest.display());
    }
    for b in list().into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(b.path);
    }
    Ok(Some(dest))
}

pub fn snapshot_before(new_text: &str) -> Result<()> {
    snapshot_checked(new_text).map(|_| ())
}

pub fn read(b: &Backup) -> Result<Settings> {
    let t = std::fs::read_to_string(&b.path).with_context(|| format!("lendo {}", b.path.display()))?;
    toml::from_str(&t).context("backup inválido")
}

/// Índice 1 = o mais recente.
pub fn nth(n: usize) -> Result<Backup> {
    let l = list();
    if n == 0 || n > l.len() {
        bail!("não há backup {n} (há {})", l.len());
    }
    Ok(l[n - 1].clone())
}

pub fn age(ts: u64) -> String {
    crate::clip::age(now().saturating_sub(ts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idade_legivel() {
        assert_eq!(age(now()), "0s");
    }
}
