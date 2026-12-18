// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Importação de pacotes (`serp import`): nada chega à configuração ativa antes de passar por todas as verificações.
//!
//! 1. lista o pacote e recusa tipos especiais (links, dispositivos), caminhos fora do formato e excesso de entradas/tamanho;
//! 2. extrai para uma pasta temporária privada (0700) ao lado da raiz;
//! 3. valida: `settings.toml` (interpretação + faixas do esquema + renderização das saídas), presets e nomes;
//! 4. publica por cópia temporária + `rename` na mesma pasta, com reversão do conjunto se algo falhar;
//! 5. **hooks importados NÃO ficam ativos**: vão para `hooks-importados/` sem permissão de execução, para você revisar
//!    e mover para `hooks/` (os seus hooks locais não são tocados).
use crate::{config::Settings, paths, presets};
use anyhow::{Context as _, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_ENTRIES: usize = 500;
const MAX_TOTAL: u64 = 20 * 1024 * 1024;
const MAX_FILE: u64 = 5 * 1024 * 1024;

/// Confere os nomes e tipos listados pelo tar (`-tvzf`): só arquivos comuns e pastas; só os três itens do formato.
pub fn check_listing(verbose: &str, names: &str) -> Result<()> {
    let vl: Vec<&str> = verbose.lines().collect();
    let nl: Vec<&str> = names.lines().collect();
    if vl.len() != nl.len() {
        bail!("listagem do pacote inconsistente");
    }
    if nl.len() > MAX_ENTRIES {
        bail!("pacote com entradas demais ({} > {MAX_ENTRIES})", nl.len());
    }
    let mut total = 0u64;
    for (v, n) in vl.iter().zip(&nl) {
        let kind = v.chars().next().unwrap_or('?');
        if kind != '-' && kind != 'd' {
            bail!("tipo de entrada não permitido ('{kind}') em: {n}");
        }
        let n = n.trim_end_matches('/');
        let ok_start = ["settings.toml", "hooks", "presets"].iter().any(|p| n == *p || n.starts_with(&format!("{p}/")));
        if n.starts_with('/') || n.split('/').any(|c| c == ".." || c == "." || c.is_empty()) || !ok_start || n.contains('\\') {
            bail!("pacote com caminho inesperado: {n}");
        }
        let size: u64 = v.split_whitespace().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0);
        if size > MAX_FILE {
            bail!("arquivo grande demais no pacote ({size} bytes): {n}");
        }
        total += size;
    }
    if total > MAX_TOTAL {
        bail!("pacote grande demais ({total} bytes descompactados)");
    }
    Ok(())
}

/// Todos os arquivos comuns de `dir` (relativos). Qualquer link ou arquivo especial é erro.
fn walk(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let ft = e.file_type()?;
        let rel = e.path().strip_prefix(base)?.to_path_buf();
        if ft.is_dir() {
            walk(&e.path(), base, out)?;
        } else if ft.is_file() {
            out.push(rel);
        } else {
            bail!("entrada especial depois da extração: {}", rel.display());
        }
    }
    Ok(())
}

/// Valida o conteúdo já extraído em `stage`. Devolve avisos (não bloqueantes).
pub fn validate_stage(stage: &Path) -> Result<Vec<String>> {
    let mut warns = vec![];
    let sfile = stage.join("settings.toml");
    if sfile.exists() {
        let txt = fs::read_to_string(&sfile).context("lendo settings.toml do pacote")?;
        let s: Settings = toml::from_str(&txt).context("settings.toml do pacote é inválido")?;
        let errs = s.validate();
        if !errs.is_empty() {
            bail!("settings.toml do pacote tem valores inválidos:\n  - {}", errs.join("\n  - "));
        }
        // renderiza as saídas em isolamento (função pura: nada é gravado)
        match crate::palette::resolve(&s) {
            Ok((pal, _)) => {
                crate::render::render_all(&s, &pal).context("as configurações do pacote não geram os arquivos do rice")?;
            }
            Err(e) => warns.push(format!("não consegui resolver a paleta neste momento ({e}); a renderização não foi conferida")),
        }
    }
    let mut files = vec![];
    walk(stage, stage, &mut files)?;
    for rel in files {
        let first = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
        match first.as_str() {
            "presets" => {
                let name = rel.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let stem = name.strip_suffix(".full.toml").or_else(|| name.strip_suffix(".toml")).with_context(|| format!("preset com extensão inesperada: {}", rel.display()))?;
                presets::valid_name(stem).with_context(|| format!("preset {}", rel.display()))?;
                if rel.components().count() != 2 {
                    bail!("preset em subpasta: {}", rel.display());
                }
                let t = fs::read_to_string(stage.join(&rel)).with_context(|| format!("lendo {}", rel.display()))?;
                let p: Settings = toml::from_str(&t).with_context(|| format!("preset inválido: {}", rel.display()))?;
                let errs = p.validate();
                if !errs.is_empty() {
                    bail!("preset {} com valores inválidos:\n  - {}", rel.display(), errs.join("\n  - "));
                }
            }
            "hooks" | "settings.toml" => {}
            _ => bail!("arquivo inesperado: {}", rel.display()),
        }
    }
    Ok(warns)
}

/// Grava `data` em `dest` por arquivo temporário + rename; devolve o conteúdo anterior (para reverter).
fn put(dest: &Path, data: &[u8], mode: Option<u32>) -> Result<Option<Vec<u8>>> {
    use std::os::unix::fs::PermissionsExt;
    let old = fs::read(dest).ok();
    if let Some(d) = dest.parent() {
        fs::create_dir_all(d)?;
    }
    let tmp = dest.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, data)?;
    if let Some(m) = mode {
        fs::set_permissions(&tmp, fs::Permissions::from_mode(m))?;
    }
    fs::rename(&tmp, dest).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(old)
}

/// Publica o conteúdo validado. Presets e hooks inativos primeiro, `settings.toml` por último; se algo falhar, desfaz o conjunto.
fn publish(stage: &Path, root: &Path, preset_dir: &Path) -> Result<Vec<String>> {
    let mut journal: Vec<(PathBuf, Option<Vec<u8>>)> = vec![];
    let mut files = vec![];
    walk(stage, stage, &mut files)?;
    files.sort_by_key(|f| f.as_os_str() == "settings.toml"); // settings.toml por último
    let mut hooks = vec![];
    let res: Result<()> = (|| {
        for rel in &files {
            let data = fs::read(stage.join(rel))?;
            let (dest, mode) = match rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).as_deref() {
                Some("presets") => (preset_dir.join(rel.strip_prefix("presets")?), None),
                Some("hooks") => {
                    hooks.push(rel.strip_prefix("hooks")?.display().to_string());
                    (root.join("hooks-importados").join(rel.strip_prefix("hooks")?), Some(0o644))
                }
                _ => (root.join(rel), None),
            };
            let old = put(&dest, &data, mode)?;
            journal.push((dest, old));
        }
        Ok(())
    })();
    if let Err(e) = res {
        let mut failed = vec![];
        for (dest, old) in journal.iter().rev() {
            let r = match old {
                Some(d) => put(dest, d, None).map(|_| ()),
                None => fs::remove_file(dest).map_err(Into::into),
            };
            if r.is_err() {
                failed.push(dest.display().to_string());
            }
        }
        if failed.is_empty() {
            bail!("falha ao publicar ({e}); tudo foi revertido, a configuração anterior continua ativa");
        }
        bail!("falha ao publicar ({e}) e NÃO consegui reverter: {} — restaure com `serp backup restore 1`", failed.join(", "));
    }
    Ok(hooks)
}

pub fn import(file: &str) -> Result<()> {
    let root = paths::root();
    let list = |args: &[&str]| -> Result<String> {
        let o = Command::new("tar").args(args).arg(file).output().context("tar não encontrado")?;
        if !o.status.success() {
            bail!("arquivo ilegível: {file}");
        }
        Ok(String::from_utf8_lossy(&o.stdout).to_string())
    };
    check_listing(&list(&["-tvzf"])?, &list(&["-tzf"])?)?;

    fs::create_dir_all(&root)?;
    // restos de uma importação interrompida
    for e in fs::read_dir(&root)?.flatten() {
        if e.file_name().to_string_lossy().starts_with(".import-") {
            let _ = fs::remove_dir_all(e.path());
        }
    }
    let stage = root.join(format!(".import-{}", std::process::id()));
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&stage).context("criando a área temporária")?;
    }
    let result = (|| -> Result<Vec<String>> {
        let st = Command::new("tar").args(["-xzf", file, "--no-same-owner", "--no-same-permissions", "-C"]).arg(&stage).status()?;
        if !st.success() {
            bail!("extração falhou");
        }
        let warns = validate_stage(&stage)?;
        // só agora o estado atual é guardado e a publicação começa
        if let Ok(cur) = fs::read_to_string(paths::settings_file()) {
            crate::backup::snapshot_before(&format!("{cur}\n# importado\n"))?; // sem backup conferido a importação não segue
        }
        let hooks = publish(&stage, &root, &presets::dir())?;
        for w in warns {
            println!("aviso: {w}");
        }
        Ok(hooks)
    })();
    let _ = fs::remove_dir_all(&stage);
    let hooks = result?;
    println!("importado em {}", root.display());
    if !hooks.is_empty() {
        println!("{} hook(s) do pacote NÃO foram ativados: estão em {}/hooks-importados (sem permissão de execução).", hooks.len(), root.display());
        println!("  revise o conteúdo e, se confiar, mova para {}/hooks e faça `chmod +x`.", root.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nori-imp-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn listagem_recusa_links_caminhos_e_excesso() {
        let ok_v = "-rw-r--r-- u/g 120 2026-01-01 00:00 settings.toml\ndrwxr-xr-x u/g 0 2026-01-01 00:00 presets/\n-rw-r--r-- u/g 10 2026-01-01 00:00 presets/a.toml\n";
        let ok_n = "settings.toml\npresets/\npresets/a.toml\n";
        assert!(check_listing(ok_v, ok_n).is_ok());
        assert!(check_listing("lrwxrwxrwx u/g 0 x x settings.toml -> /etc/passwd\n", "settings.toml\n").is_err(), "link simbólico");
        assert!(check_listing("hrw-r--r-- u/g 0 x x settings.toml link to presets/a\n", "settings.toml\n").is_err(), "link físico");
        assert!(check_listing("-rw-r--r-- u/g 1 x x x\n", "../fora\n").is_err());
        assert!(check_listing("-rw-r--r-- u/g 1 x x x\n", "/etc/passwd\n").is_err());
        assert!(check_listing("-rw-r--r-- u/g 1 x x x\n", "bin/serp\n").is_err(), "fora do formato");
        assert!(check_listing("-rw-r--r-- u/g 1 x x x\n", "presets/../../x\n").is_err());
        assert!(check_listing("-rw-r--r-- u/g 99999999 x x x\n", "settings.toml\n").is_err(), "arquivo grande");
        let many: String = (0..600).map(|i| format!("presets/{i}.toml\n")).collect();
        let manyv: String = (0..600).map(|_| "-rw-r--r-- u/g 1 x x x\n".to_string()).collect();
        assert!(check_listing(&manyv, &many).is_err(), "entradas demais");
    }

    #[test]
    fn validacao_recusa_toml_ruim_valor_fora_da_faixa_e_preset_ruim() {
        let d = tmp("val");
        fs::write(d.join("settings.toml"), "isto não é toml [[[").unwrap();
        assert!(validate_stage(&d).is_err());
        fs::write(d.join("settings.toml"), "[motion]\nslide_px = 1000\n").unwrap();
        let e = format!("{:#}", validate_stage(&d).unwrap_err());
        assert!(e.contains("motion.slide_px"), "{e}");
        fs::write(d.join("settings.toml"), "[bar]\nposition = \"top\"\n").unwrap();
        fs::create_dir_all(d.join("presets")).unwrap();
        fs::write(d.join("presets/ruim.toml"), "[bar]\nposition = \"diagonal\"\n").unwrap();
        assert!(format!("{:#}", validate_stage(&d).unwrap_err()).contains("bar.position"));
        fs::write(d.join("presets/ruim.toml"), "[bar]\nposition = \"top\"\n").unwrap();
        fs::write(d.join("presets/nome ruim!.toml"), "").unwrap();
        assert!(validate_stage(&d).is_err(), "nome de preset inválido");
        fs::remove_file(d.join("presets/nome ruim!.toml")).unwrap();
        assert!(validate_stage(&d).is_ok());
    }

    #[test]
    fn link_depois_da_extracao_e_recusado() {
        let d = tmp("lnk");
        std::os::unix::fs::symlink("/etc/passwd", d.join("settings.toml")).unwrap();
        assert!(validate_stage(&d).is_err());
    }

    #[test]
    fn publicar_e_reverter_o_conjunto() {
        let d = tmp("pub");
        let (stage, root, pdir) = (d.join("stage"), d.join("root"), d.join("root/presets"));
        fs::create_dir_all(stage.join("presets")).unwrap();
        fs::create_dir_all(stage.join("hooks/wallpaper.d")).unwrap();
        fs::create_dir_all(&pdir).unwrap();
        fs::write(root.join("settings.toml"), "ANTIGO").unwrap();
        fs::write(pdir.join("a.toml"), "A-ANTIGO").unwrap();
        fs::write(stage.join("settings.toml"), "NOVO").unwrap();
        fs::write(stage.join("presets/a.toml"), "A-NOVO").unwrap();
        fs::write(stage.join("hooks/wallpaper.d/x.sh"), "#!/bin/sh\necho oi").unwrap();
        let hooks = publish(&stage, &root, &pdir).unwrap();
        assert_eq!(fs::read_to_string(root.join("settings.toml")).unwrap(), "NOVO");
        assert_eq!(fs::read_to_string(pdir.join("a.toml")).unwrap(), "A-NOVO");
        assert_eq!(hooks.len(), 1);
        use std::os::unix::fs::PermissionsExt;
        let h = root.join("hooks-importados/wallpaper.d/x.sh");
        assert!(h.exists() && fs::metadata(&h).unwrap().permissions().mode() & 0o111 == 0, "hook importado fica inativo");
        assert!(!root.join("hooks").exists(), "hooks locais não são tocados");
        // falha no meio: o destino de settings.toml vira uma pasta → rename falha → tudo volta
        fs::write(root.join("settings.toml"), "ANTIGO").unwrap();
        fs::write(pdir.join("a.toml"), "A-ANTIGO").unwrap();
        fs::remove_file(root.join("settings.toml")).unwrap();
        fs::create_dir_all(root.join("settings.toml")).unwrap();
        let e = publish(&stage, &root, &pdir).unwrap_err().to_string();
        assert!(e.contains("revertido") || e.contains("reverter"), "{e}");
        assert_eq!(fs::read_to_string(pdir.join("a.toml")).unwrap(), "A-ANTIGO", "o preset publicado antes foi revertido");
    }
}
