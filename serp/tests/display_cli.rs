// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Integração da CLI de monitores e atalhos com um `xrandr` SIMULADO no PATH.
//! HOME, XDG e SERP_DIR são temporários; não há DISPLAY, D-Bus nem sessão real. O `xrandr` falso registra cada chamada, responde
//! `--query` com o cenário pedido e RECUSA (status 1) qualquer aplicação — exatamente o caso que antes gravava o TOML.
use std::path::{Path, PathBuf};
use std::process::Command;

const QUERY: &str = "Screen 0: minimum 8 x 8, current 1920 x 1080, maximum 32767 x 32767\neDP-1 connected primary 1920x1080+0+0 (normal left inverted right x axis y axis) 340mm x 190mm\n   1920x1080     60.00*+  48.00\nHDMI-1 connected (normal left inverted right x axis y axis)\n   1366x768      60.00 +\n";

struct Env {
    dir: PathBuf,
}

impl Env {
    /// Prepara raiz, HOME, XDG e o `xrandr` falso. `aplica` decide se a aplicação é aceita.
    fn new(tag: &str, aplica: bool) -> Env {
        let dir = std::env::temp_dir().join(format!("serp-cli-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("root")).unwrap();
        std::fs::create_dir_all(dir.join("home")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/../settings.example.toml"), dir.join("root/settings.toml")).unwrap();
        let log = dir.join("xrandr.log");
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1\" in\n  --query) cat <<'EOF'\n{QUERY}EOF\n    ;;\n  *) echo 'xrandr: falha simulada do driver' >&2; exit {};;\nesac\n",
            log.display(),
            if aplica { 0 } else { 1 }
        );
        let p = dir.join("bin/xrandr");
        std::fs::write(&p, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Env { dir }
    }

    fn settings(&self) -> PathBuf {
        self.dir.join("root/settings.toml")
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        let path = format!("{}:{}", self.dir.join("bin").display(), std::env::var("PATH").unwrap_or_default());
        Command::new(env!("CARGO_BIN_EXE_serp"))
            .args(args)
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.dir.join("home"))
            .env("SERP_DIR", self.dir.join("root"))
            .env("XDG_RUNTIME_DIR", self.dir.join("home"))
            .env("SERP_NO_RELOAD", "1")
            .env("SERP_NO_THEMES", "1")
            .output()
            .unwrap()
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.join("xrandr.log")).unwrap_or_default()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn texto(o: &std::process::Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

fn bytes(p: &Path) -> Vec<u8> {
    std::fs::read(p).unwrap()
}

#[test]
fn display_extend_com_recusa_do_xrandr_sai_com_erro_e_nao_grava() {
    let env = Env::new("extend-recusa", false);
    let antes = bytes(&env.settings());
    let o = env.run(&["display", "extend"]);
    let t = texto(&o);
    assert!(!o.status.success(), "devia falhar: {t}");
    assert!(t.contains("xrandr") && t.contains("falha simulada"), "{t}");
    assert_eq!(bytes(&env.settings()), antes, "o settings.toml não pode mudar quando a aplicação falha");
    let c = env.calls();
    assert!(c.contains("--query"), "consultou o estado real: {c}");
    assert!(c.lines().count() >= 3, "tentou aplicar e reverter: {c}");
}

#[test]
fn display_only_inexistente_recusa_antes_de_gravar() {
    let env = Env::new("only-inexistente", true);
    let antes = bytes(&env.settings());
    let o = env.run(&["display", "only", "INEXISTENTE"]);
    let t = texto(&o);
    assert!(!o.status.success(), "devia falhar: {t}");
    assert!(t.contains("INEXISTENTE") && t.contains("eDP-1") && t.contains("HDMI-1"), "diz quais existem: {t}");
    assert_eq!(bytes(&env.settings()), antes);
    assert!(!env.calls().lines().any(|l| !l.starts_with("--query")), "nada foi aplicado");
}

#[test]
fn keys_set_recusa_letra_solta_sem_gravacao() {
    let env = Env::new("keys-solta", true);
    let antes = bytes(&env.settings());
    let o = env.run(&["keys", "set", "control_center", "x"]);
    let t = texto(&o);
    assert!(!o.status.success(), "devia recusar: {t}");
    assert!(t.contains("recusada") || t.contains("modificador"), "{t}");
    assert_eq!(bytes(&env.settings()), antes);
}

#[test]
fn keys_set_com_conflito_recusa_e_orienta_sem_gravar() {
    let env = Env::new("keys-conflito", true);
    let antes = bytes(&env.settings());
    let o = env.run(&["keys", "set", "control_center", "super+t"]);
    let t = texto(&o);
    assert!(!o.status.success(), "devia recusar: {t}");
    assert!(t.contains("Terminal") && t.contains("terminal"), "mostra a ação afetada: {t}");
    assert!(t.contains("--swap") && t.contains("--force"), "oferece a resolução explícita: {t}");
    assert_eq!(bytes(&env.settings()), antes);
}

#[test]
fn keys_set_force_preserva_as_duas_e_grava() {
    let env = Env::new("keys-force", true);
    let o = env.run(&["keys", "set", "control_center", "super+t", "--force"]);
    assert!(o.status.success(), "{}", texto(&o));
    let t = std::fs::read_to_string(env.settings()).unwrap();
    assert!(t.contains("control_center"), "{t}");
    assert!(t.contains("super+t") || t.contains("super + t"), "{t}");
}

fn estado(env: &Env) -> PathBuf {
    let d = env.dir.join("home/.local/state/bspwm-serp");
    std::fs::create_dir_all(&d).unwrap();
    d.join("display-confirm")
}

#[test]
fn vigia_com_token_novo_nao_desfaz_layout_de_outra_operacao() {
    let env = Env::new("vigia-token", true);
    let pend = estado(&env);
    std::fs::write(&pend, "token-novo\n0\n[{\"name\":\"eDP-1\"}]").unwrap();
    let o = env.run(&["display", "confirm-watch", "token-antigo"]);
    assert!(o.status.success(), "{}", texto(&o));
    assert_eq!(env.calls(), "", "temporizador antigo não pode tocar nas telas");
    assert!(pend.exists(), "o pendente da operação nova continua");
}

#[test]
fn vigia_com_prazo_vencido_devolve_as_telas_e_remove_o_pendente() {
    let env = Env::new("vigia-prazo", true);
    let pend = estado(&env);
    std::fs::write(&pend, "t1\n0\n[{\"name\":\"eDP-1\"}]").unwrap();
    let o = env.run(&["display", "confirm-watch", "t1"]);
    assert!(o.status.success(), "{}", texto(&o));
    let c = env.calls();
    assert!(c.contains("--output eDP-1") && c.contains("--pos 0x0"), "reverteu com o snapshot: {c}");
    assert!(!pend.exists(), "o pendente foi consumido");
}

#[test]
fn display_apply_dry_run_nao_chama_aplicacao() {
    let env = Env::new("dryrun", true);
    let antes = bytes(&env.settings());
    let o = env.run(&["display", "apply", "--dry-run"]);
    assert!(o.status.success(), "{}", texto(&o));
    assert!(env.calls().lines().all(|l| l.starts_with("--query")), "só consultou: {}", env.calls());
    assert_eq!(bytes(&env.settings()), antes);
}

#[test]
fn keys_set_swap_troca_as_duas_em_uma_operacao() {
    let env = Env::new("keys-swap", true);
    let o = env.run(&["keys", "set", "control_center", "super + t", "--swap"]);
    let saida = texto(&o);
    assert!(o.status.success(), "{saida}");
    let d: toml::Value = toml::from_str(&std::fs::read_to_string(env.settings()).unwrap()).unwrap();
    let kb = d.get("keybinds").and_then(|k| k.as_table()).cloned().unwrap_or_default();
    assert_eq!(kb.get("control_center").and_then(|v| v.as_str()), Some("super + t"), "{kb:?}");
    assert_eq!(kb.get("terminal").and_then(|v| v.as_str()), Some("super + c"), "a antiga do control_center foi para terminal: {kb:?}");
}
