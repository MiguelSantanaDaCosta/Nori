// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Equalizador de 10 bandas de verdade, em cima do PipeWire (`filter-chain` com filtros `bq_peaking`).
//!
//! Ligar o EQ sobe um processo `pipewire -c nori-eq.conf` que cria o sink virtual "Nori Equalizer"; ele vira a saída padrão e
//! entrega o som processado ao dispositivo que estava em uso. Os ganhos mudam ao vivo (`pw-cli set-param`), sem cortar o áudio.
//! Desligar devolve a saída padrão ao dispositivo original e encerra o processo. O estado (ligado, ganhos, predefinição) fica em
//! `~/.local/state/bspwm-serp/eq.json` e é restaurado no login.
//!
//!   serp audio eq on|off|toggle|status|restore
//!   serp audio eq preset flat|bass|vocal|night|vshape
//!   serp audio eq set 3 +4.5        (banda 1 a 10, em dB)
use crate::paths;
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const FREQS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const LABELS: [&str; 10] = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
pub const SINK: &str = "nori_eq_sink";
pub const MAX_DB: f32 = 12.0;

pub const PRESETS: &[(&str, &str, [f32; 10])] = &[
    ("flat", "Flat", [0.0; 10]),
    ("bass", "Graves", [7.5, 6.0, 3.5, 1.0, -0.5, 0.0, 1.0, 2.0, 3.0, 3.5]),
    ("vocal", "Vocal", [-3.0, -2.0, 0.0, 2.0, 4.5, 5.5, 4.0, 2.0, 0.0, -1.0]),
    ("night", "Noite", [-4.0, -2.5, 0.0, 1.5, 2.0, 1.5, 0.0, -2.0, -4.0, -5.0]),
    ("vshape", "V", [6.0, 4.5, 1.5, -1.5, -3.0, -2.0, 1.0, 3.5, 5.5, 6.5]),
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct EqState {
    pub enabled: bool,
    pub gains: [f32; 10],
    /// id da predefinição escolhida ("" = ganhos personalizados)
    pub preset: String,
    /// saída padrão de antes de ligar o EQ (para devolver ao desligar)
    pub prev_sink: String,
}

impl Default for EqState {
    fn default() -> Self {
        Self { enabled: false, gains: [0.0; 10], preset: "flat".into(), prev_sink: String::new() }
    }
}

fn state_file() -> std::path::PathBuf {
    paths::state_dir().join("eq.json")
}

pub fn load() -> EqState {
    std::fs::read_to_string(state_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(s: &EqState) {
    let _ = std::fs::create_dir_all(paths::state_dir());
    if let Ok(t) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(state_file(), t);
    }
}

fn conf_path() -> std::path::PathBuf {
    paths::root().join("generated/nori-eq.conf")
}

/// Arquivo de configuração do PipeWire para o `filter-chain` (função pura, testada).
pub fn gen_conf(target: &str, gains: &[f32; 10]) -> String {
    let nodes: String = FREQS
        .iter()
        .zip(gains)
        .enumerate()
        .map(|(i, (f, g))| format!("          {{ type = builtin name = eq_band_{} label = bq_peaking control = {{ Freq = {f} Q = 1.0 Gain = {:.2} }} }}\n", i + 1, g.clamp(-MAX_DB, MAX_DB)))
        .collect();
    let links: String = (1..10).map(|i| format!("          {{ output = \"eq_band_{i}:Out\" input = \"eq_band_{}:In\" }}\n", i + 1)).collect();
    format!(
        "# GERADO pelo serp - nao edite\n\
         context.properties = {{ log.level = 0 }}\n\
         context.spa-libs = {{\n  audio.convert.* = audioconvert/libspa-audioconvert\n  support.*       = support/libspa-support\n}}\n\
         context.modules = [\n\
           {{ name = libpipewire-module-rt args = {{ nice.level = -11 }} flags = [ ifexists nofail ] }}\n\
           {{ name = libpipewire-module-protocol-native }}\n\
           {{ name = libpipewire-module-client-node }}\n\
           {{ name = libpipewire-module-adapter }}\n\
           {{ name = libpipewire-module-filter-chain\n\
             args = {{\n\
               node.description = \"Nori Equalizer\"\n\
               media.name = \"Nori Equalizer\"\n\
               filter.graph = {{\n        nodes = [\n{nodes}        ]\n        links = [\n{links}        ]\n      }}\n\
               audio.channels = 2\n\
               audio.position = [ FL FR ]\n\
               capture.props = {{ node.name = \"{SINK}\" media.class = Audio/Sink }}\n\
               playback.props = {{ node.name = \"nori_eq_out\" node.passive = true target.object = \"{target}\" }}\n\
             }}\n\
           }}\n\
         ]\n"
    )
}

fn out(prog: &str, args: &[&str]) -> String {
    Command::new(prog).args(args).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// PID do `pipewire -c nori-eq.conf`, se estiver rodando.
pub fn chain_pid() -> Option<u32> {
    for e in std::fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<u32>() else { continue };
        if std::fs::read_to_string(e.path().join("comm")).map(|c| c.trim() == "pipewire").unwrap_or(false) && std::fs::read_to_string(e.path().join("cmdline")).map(|c| c.contains("nori-eq.conf")).unwrap_or(false) {
            return Some(pid);
        }
    }
    None
}

/// Id do nó do sink virtual no grafo do PipeWire.
pub fn node_id() -> Option<u32> {
    parse_node_id(&out("pw-dump", &[]))
}

pub fn parse_node_id(dump: &str) -> Option<u32> {
    let v: serde_json::Value = serde_json::from_str(dump).ok()?;
    v.as_array()?.iter().find(|o| o["info"]["props"]["node.name"] == SINK).and_then(|o| o["id"].as_u64()).map(|i| i as u32)
}

/// Texto do `pw-cli set-param` para os ganhos.
pub fn params_payload(gains: &[f32; 10]) -> String {
    let p: Vec<String> = gains.iter().enumerate().map(|(i, g)| format!("\"eq_band_{}:Gain\" {:.2}", i + 1, g.clamp(-MAX_DB, MAX_DB))).collect();
    format!("{{ params = [ {} ] }}", p.join(" "))
}

fn push_gains(id: u32, gains: &[f32; 10]) {
    let _ = Command::new("pw-cli").args(["set-param", &id.to_string(), "Props", &params_payload(gains)]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

pub fn default_sink() -> String {
    out("pactl", &["get-default-sink"])
}

/// Liga o EQ: sobe o filter-chain apontando para a saída atual e o torna a saída padrão.
pub fn start() -> Result<()> {
    let mut st = load();
    let mut target = default_sink();
    if target == SINK {
        target = st.prev_sink.clone(); // já era o padrão (ex.: reinício): mantém o destino anterior
    }
    if target.is_empty() {
        bail!("não encontrei a saída de áudio padrão (pactl get-default-sink)");
    }
    if let Some(p) = chain_pid() {
        let _ = Command::new("kill").arg(p.to_string()).status();
        std::thread::sleep(Duration::from_millis(300));
    }
    std::fs::create_dir_all(conf_path().parent().unwrap())?;
    std::fs::write(conf_path(), gen_conf(&target, &st.gains))?;
    Command::new("setsid").args(["-f", "pipewire", "-c"]).arg(conf_path()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().context("não consegui iniciar o pipewire (filter-chain)")?;
    let t0 = Instant::now();
    let id = loop {
        if let Some(i) = node_id() {
            break i;
        }
        if t0.elapsed() > Duration::from_secs(5) {
            bail!("o sink do equalizador não apareceu (o módulo filter-chain está instalado?)");
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    push_gains(id, &st.gains);
    st.prev_sink = target;
    st.enabled = true;
    save(&st);
    // mesma altura de antes: o EQ entra em 100 % (o volume do dispositivo continua como estava)
    let _ = Command::new("wpctl").args(["set-volume", &id.to_string(), "1.0"]).status();
    let _ = Command::new("pactl").args(["set-default-sink", SINK]).status();
    Ok(())
}

/// Desliga: devolve a saída original e encerra o filter-chain.
pub fn stop() -> Result<()> {
    let mut st = load();
    if !st.prev_sink.is_empty() {
        let _ = Command::new("pactl").args(["set-default-sink", &st.prev_sink]).status();
    }
    std::thread::sleep(Duration::from_millis(250));
    if let Some(p) = chain_pid() {
        let _ = Command::new("kill").arg(p.to_string()).status();
    }
    st.enabled = false;
    save(&st);
    Ok(())
}

pub fn is_on() -> bool {
    chain_pid().is_some() && default_sink() == SINK
}

pub fn toggle() -> Result<()> {
    if is_on() { stop() } else { start() }
}

/// Define os ganhos (e a predefinição); aplica ao vivo se o EQ está rodando.
pub fn set_gains(gains: [f32; 10], preset: &str) {
    let mut st = load();
    st.gains = gains.map(|g| g.clamp(-MAX_DB, MAX_DB));
    st.preset = preset.to_string();
    save(&st);
    if chain_pid().is_some() {
        if let Some(id) = node_id() {
            push_gains(id, &st.gains);
        }
    }
}

pub fn preset_gains(id: &str) -> Option<[f32; 10]> {
    PRESETS.iter().find(|(i, _, _)| *i == id).map(|(_, _, g)| *g)
}

/// No login: se o EQ estava ligado, sobe de novo.
pub fn restore() -> Result<()> {
    let st = load();
    if st.enabled && chain_pid().is_none() {
        start()?;
    }
    Ok(())
}

pub fn run_cmd(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("on") => start(),
        Some("off") => stop(),
        Some("toggle") => toggle(),
        Some("restore") => restore(),
        Some("status") | None => {
            let st = load();
            println!("eq: {} · predefinição: {} · saída padrão: {}", if is_on() { "ligado" } else { "desligado" }, if st.preset.is_empty() { "personalizada" } else { &st.preset }, default_sink());
            println!("ganhos (dB): {}", st.gains.iter().map(|g| format!("{g:+.1}")).collect::<Vec<_>>().join(" "));
            Ok(())
        }
        Some("preset") => {
            let id = args.get(1).map(String::as_str).unwrap_or("flat");
            let g = preset_gains(id).with_context(|| format!("predefinição desconhecida: {id} (use {})", PRESETS.iter().map(|p| p.0).collect::<Vec<_>>().join(" | ")))?;
            set_gains(g, id);
            Ok(())
        }
        Some("set") => {
            let band: usize = args.get(1).and_then(|b| b.parse().ok()).filter(|b| (1..=10).contains(b)).context("banda de 1 a 10")?;
            let db: f32 = args.get(2).and_then(|d| d.parse().ok()).context("ganho em dB (ex.: +4.5)")?;
            let mut g = load().gains;
            g[band - 1] = db;
            set_gains(g, "");
            Ok(())
        }
        Some(o) => bail!("uso: serp audio eq on|off|toggle|status|restore|preset <nome>|set <banda> <dB> (recebi '{o}')"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuracao_do_filter_chain() {
        let mut g = [0.0; 10];
        g[0] = 6.0;
        g[9] = 99.0; // acima do limite: corta em +12
        let c = gen_conf("alsa_output.teste", &g);
        assert!(c.contains("name = eq_band_1 label = bq_peaking control = { Freq = 31 Q = 1.0 Gain = 6.00 }"), "{c}");
        assert!(c.contains("name = eq_band_10 label = bq_peaking control = { Freq = 16000 Q = 1.0 Gain = 12.00 }"));
        assert!(c.contains("target.object = \"alsa_output.teste\""));
        assert!(c.contains("{ output = \"eq_band_9:Out\" input = \"eq_band_10:In\" }"));
        assert_eq!(c.matches("bq_peaking").count(), 10);
        assert_eq!(c.matches("output = \"eq_band_").count(), 9);
    }

    #[test]
    fn payload_e_id_do_no() {
        let p = params_payload(&[1.0, -2.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 30.0]);
        assert!(p.starts_with("{ params = [ \"eq_band_1:Gain\" 1.00 \"eq_band_2:Gain\" -2.50"));
        assert!(p.contains("\"eq_band_10:Gain\" 12.00"));
        let dump = r#"[{"id":31,"info":{"props":{"node.name":"outro"}}},{"id":76,"info":{"props":{"node.name":"nori_eq_sink"}}}]"#;
        assert_eq!(parse_node_id(dump), Some(76));
        assert_eq!(parse_node_id("[]"), None);
        assert_eq!(parse_node_id("lixo"), None);
    }

    #[test]
    fn predefinicoes() {
        assert_eq!(preset_gains("flat"), Some([0.0; 10]));
        assert!(preset_gains("bass").unwrap()[0] > 5.0);
        assert_eq!(preset_gains("x"), None);
        assert!(PRESETS.iter().all(|(_, _, g)| g.iter().all(|x| x.abs() <= MAX_DB)));
    }
}
