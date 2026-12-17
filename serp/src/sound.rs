// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Sons de eventos do desktop: notificação, bloquear/desbloquear, launcher, captura de tela…
//!
//! - Tudo começa **desligado** (`sounds.enabled = false`); cada evento tem um arquivo associado (vazio = mudo).
//! - Os sons embutidos são **sintetizados pelo próprio Nori** (ondas senoidais, sem amostras de terceiros → sem direitos autorais)
//!   e gravados em `<raiz>/sounds/nori/` na primeira vez. Os seus ficam em `<raiz>/sounds/` (`serp sound add`).
//! - Também dá para usar qualquer arquivo do disco e os sons do sistema (`/usr/share/sounds`).
//! - Toca com `pw-play` (PipeWire), senão `paplay`, senão `canberra-gtk-play`; nunca bloqueia quem chamou.
//!
//!   serp sound play EVENTO|ARQUIVO · list · set EVENTO ARQUIVO|off · add ARQUIVO [NOME] · remove NOME · on|off · notify …
use crate::config::{Settings, Sounds};
use crate::paths;
use anyhow::{Context as _, Result, bail};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// (id, rótulo, som embutido padrão)
pub const EVENTS: &[(&str, &str, &str)] = &[
    ("notification", "Notificação", "nori-notify"),
    ("notification_critical", "Notificação crítica", "nori-alert"),
    ("lock", "Bloquear a tela", "nori-lock"),
    ("unlock", "Desbloquear", "nori-unlock"),
    ("wrong_password", "Senha errada", "nori-error"),
    ("launcher", "Abrir o launcher", "nori-pop"),
    ("power_menu", "Menu de energia", "nori-pop"),
    ("control_center", "Central de controle", "nori-pop"),
    ("screenshot", "Captura de tela", "nori-shutter"),
    ("battery_low", "Bateria baixa", "nori-alert"),
    ("monitor", "Monitor conectado/alterado", "nori-chime"),
    ("session_start", "Início da sessão", "nori-chime"),
];

pub fn is_event(id: &str) -> bool {
    EVENTS.iter().any(|e| e.0 == id)
}

pub fn user_dir() -> PathBuf {
    paths::root().join("sounds")
}

pub fn builtin_dir() -> PathBuf {
    user_dir().join("nori")
}

const SYSTEM_DIRS: &[&str] = &["/usr/share/sounds/freedesktop/stereo", "/usr/share/sounds/ocean/stereo"];
const EXTS: &[&str] = &["wav", "ogg", "oga", "mp3", "flac", "opus"];

// ───────────────────────── síntese dos sons embutidos ─────────────────────────
const RATE: u32 = 44_100;

/// Uma nota: seno (+ harmônicos) com ataque curto e queda exponencial. `start`/`dur` em segundos.
fn note(buf: &mut [f32], start: f32, dur: f32, freq: f32, amp: f32, partials: &[(f32, f32)]) {
    let s0 = (start * RATE as f32) as usize;
    let n = (dur * RATE as f32) as usize;
    for i in 0..n {
        let Some(slot) = buf.get_mut(s0 + i) else { break };
        let t = i as f32 / RATE as f32;
        let attack = (t / 0.004).min(1.0);
        let env = attack * (-t * (5.0 / dur)).exp();
        let mut v = (std::f32::consts::TAU * freq * t).sin();
        for (mult, a) in partials {
            v += a * (std::f32::consts::TAU * freq * mult * t).sin();
        }
        *slot += v * env * amp;
    }
}

fn silence(sec: f32) -> Vec<f32> {
    vec![0.0; (sec * RATE as f32) as usize]
}

/// Amostras (mono, -1..1) de um som embutido; None se o nome não for embutido.
pub fn synth(name: &str) -> Option<Vec<f32>> {
    let bell: &[(f32, f32)] = &[(2.0, 0.35), (3.0, 0.12)];
    let mut b;
    match name {
        "nori-notify" => {
            b = silence(0.55);
            note(&mut b, 0.0, 0.22, 659.25, 0.45, bell);
            note(&mut b, 0.11, 0.40, 880.0, 0.45, bell);
        }
        "nori-alert" => {
            b = silence(0.75);
            note(&mut b, 0.0, 0.18, 523.25, 0.5, &[(2.0, 0.25)]);
            note(&mut b, 0.2, 0.18, 523.25, 0.5, &[(2.0, 0.25)]);
            note(&mut b, 0.4, 0.32, 392.0, 0.5, &[(2.0, 0.25)]);
        }
        "nori-lock" => {
            b = silence(0.7);
            note(&mut b, 0.0, 0.25, 880.0, 0.4, bell);
            note(&mut b, 0.16, 0.5, 587.33, 0.45, bell);
        }
        "nori-unlock" => {
            b = silence(0.8);
            note(&mut b, 0.0, 0.25, 523.25, 0.4, bell);
            note(&mut b, 0.1, 0.25, 659.25, 0.4, bell);
            note(&mut b, 0.2, 0.5, 783.99, 0.45, bell);
        }
        "nori-error" => {
            b = silence(0.5);
            note(&mut b, 0.0, 0.14, 196.0, 0.6, &[(2.0, 0.5), (3.0, 0.3)]);
            note(&mut b, 0.17, 0.2, 164.81, 0.6, &[(2.0, 0.5), (3.0, 0.3)]);
        }
        "nori-pop" => {
            b = silence(0.12);
            note(&mut b, 0.0, 0.07, 1046.5, 0.5, &[(2.0, 0.2)]);
        }
        "nori-chime" => {
            b = silence(0.9);
            note(&mut b, 0.0, 0.8, 1046.5, 0.4, &[(2.0, 0.4), (3.0, 0.2), (4.2, 0.1)]);
        }
        "nori-shutter" => {
            b = silence(0.18);
            // ruído curto (gerador congruencial: determinístico) + um "clique" grave
            let mut x: u32 = 12345;
            for i in 0..(0.05 * RATE as f32) as usize {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = ((x >> 16) as f32 / 32768.0) - 1.0;
                b[i] += n * 0.35 * (-(i as f32) / (0.012 * RATE as f32)).exp();
            }
            note(&mut b, 0.0, 0.1, 180.0, 0.35, &[]);
        }
        _ => return None,
    }
    Some(b)
}

pub fn builtin_names() -> Vec<&'static str> {
    vec!["nori-notify", "nori-alert", "nori-lock", "nori-unlock", "nori-error", "nori-pop", "nori-chime", "nori-shutter"]
}

/// WAV PCM 16 bits mono.
pub fn wav_bytes(samples: &[f32]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let mut v = Vec::with_capacity(44 + data.len());
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data.len() as u32).to_le_bytes());
    v.extend_from_slice(&data);
    v
}

/// Grava os sons embutidos que ainda não existem (não sobrescreve: você pode ter trocado algum).
pub fn ensure_builtin() {
    let d = builtin_dir();
    let _ = std::fs::create_dir_all(&d);
    for n in builtin_names() {
        let f = d.join(format!("{n}.wav"));
        if !f.exists() {
            if let Some(s) = synth(n) {
                let _ = std::fs::write(f, wav_bytes(&s));
            }
        }
    }
}

// ───────────────────────── encontrar e listar sons ─────────────────────────
fn with_ext(base: &Path) -> Option<PathBuf> {
    if base.is_file() {
        return Some(base.to_path_buf());
    }
    EXTS.iter().map(|e| PathBuf::from(format!("{}.{e}", base.display()))).find(|p| p.is_file())
}

/// Nome ou caminho → arquivo. Vazio = None (mudo). Procura em: caminho dado, `sounds/`, `sounds/nori/`, sons do sistema.
pub fn resolve(name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') || name.starts_with("~/") {
        // caminho explícito: precisa ser um arquivo de áudio (por extensão), não qualquer arquivo do disco
        let p = with_ext(&paths::expand(name))?;
        return p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str())).then_some(p);
    }
    if name.contains("..") {
        return None;
    }
    [user_dir(), builtin_dir()].iter().find_map(|d| with_ext(&d.join(name))).or_else(|| SYSTEM_DIRS.iter().find_map(|d| with_ext(&Path::new(d).join(name))))
}

fn sounds_in(dir: &Path, prefix: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_file() && e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| EXTS.contains(&x.to_ascii_lowercase().as_str())))
                .filter_map(|e| e.path().file_stem().map(|s| format!("{prefix}{}", s.to_string_lossy())))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Itens do seletor: "(desligado)", embutidos, os seus e os do sistema.
pub fn picker_items() -> Vec<String> {
    ensure_builtin();
    let mut v = vec![OFF_LABEL.to_string()];
    v.extend(sounds_in(&builtin_dir(), ""));
    v.extend(sounds_in(&user_dir(), ""));
    for d in SYSTEM_DIRS {
        v.extend(sounds_in(Path::new(d), ""));
    }
    v.dedup();
    v
}

pub const OFF_LABEL: &str = "(desligado)";

// ───────────────────────── tocar ─────────────────────────
fn in_path(p: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|v| std::env::split_paths(&v).any(|d| d.join(p).is_file()))
}

/// Comando (programa, argumentos) que toca `file` com `volume` (0–100). Função pura, testada.
pub fn player_command(file: &Path, volume: u32, has: &dyn Fn(&str) -> bool) -> Option<(String, Vec<String>)> {
    let v = volume.min(100);
    if has("pw-play") {
        Some(("pw-play".into(), vec![format!("--volume={:.2}", v as f32 / 100.0), file.display().to_string()]))
    } else if has("paplay") {
        Some(("paplay".into(), vec![format!("--volume={}", (v as f32 / 100.0 * 65536.0) as u32), file.display().to_string()]))
    } else if has("canberra-gtk-play") {
        Some(("canberra-gtk-play".into(), vec!["-f".into(), file.display().to_string()]))
    } else {
        None
    }
}

/// Toca em segundo plano (não espera terminar).
pub fn play_file(file: &Path, volume: u32) {
    let Some((prog, args)) = player_command(file, volume, &in_path) else { return };
    if let Ok(mut child) = Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        // recolhe o processo quando terminar (em daemons longos, evita zumbis)
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

/// O dunst está pausado (não perturbe)?
fn dnd() -> bool {
    Command::new("dunstctl").arg("is-paused").stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true").unwrap_or(false)
}

/// Decide se um evento toca: som ligado, evento com arquivo, e não em "não perturbe". Função pura, testada.
pub fn should_play(s: &Sounds, event: &str, paused: bool) -> Option<String> {
    if !s.enabled || (s.mute_on_dnd && paused) {
        return None;
    }
    let f = s.file(event)?;
    (!f.trim().is_empty()).then(|| f.to_string())
}

/// Toca o som do evento, se estiver configurado. Seguro para chamar de qualquer lugar: nunca falha nem bloqueia.
pub fn event(id: &str) {
    let Ok(s) = Settings::load() else { return };
    if !s.sounds.enabled {
        return;
    }
    let Some(name) = should_play(&s.sounds, id, s.sounds.mute_on_dnd && dnd()) else { return };
    ensure_builtin();
    if let Some(f) = resolve(&name) {
        play_file(&f, s.sounds.volume);
    }
}

/// Eventos de gancho do Nori que também têm som.
pub fn for_hook(hook: &str) {
    match hook {
        "screenshot" => event("screenshot"),
        "session-start" => event("session_start"),
        "monitors" => event("monitor"),
        _ => {}
    }
}

/// Prévia no seletor (toca mesmo com os sons desligados: é para você ouvir antes de escolher).
pub fn preview(name: &str, volume: u32) {
    if name == OFF_LABEL {
        return;
    }
    ensure_builtin();
    if let Some(f) = resolve(name) {
        play_file(&f, volume);
    }
}

/// Qual evento corresponde a uma notificação do dunst (app, urgência).
pub fn notification_event(app: &str, urgency: &str) -> &'static str {
    if app.eq_ignore_ascii_case("Bateria") {
        "battery_low"
    } else if urgency.eq_ignore_ascii_case("critical") {
        "notification_critical"
    } else {
        "notification"
    }
}

// ───────────────────────── adicionar / remover ─────────────────────────
/// Copia um arquivo de som para `sounds/` (opcionalmente com outro nome). Devolve o nome para usar em `set`.
pub fn add(src: &str, name: Option<&str>) -> Result<String> {
    let src = paths::expand(src);
    if !src.is_file() {
        bail!("arquivo não encontrado: {}", src.display());
    }
    let ext = src.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if !EXTS.contains(&ext.as_str()) {
        bail!("formato não suportado '{ext}': use {}", EXTS.join(", "));
    }
    if std::fs::metadata(&src)?.len() > 20 * 1024 * 1024 {
        bail!("arquivo grande demais para um som de evento (máx. 20 MB)");
    }
    let stem = name.map(str::to_string).or_else(|| src.file_stem().map(|s| s.to_string_lossy().to_string())).unwrap_or_default();
    if stem.is_empty() || stem.len() > 60 || !stem.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.')) || stem.contains("..") {
        bail!("nome inválido '{stem}': use letras, números, espaço, '-', '_' e '.' (até 60)");
    }
    std::fs::create_dir_all(user_dir())?;
    let dest = user_dir().join(format!("{stem}.{ext}"));
    std::fs::copy(&src, &dest).with_context(|| format!("copiando para {}", dest.display()))?;
    Ok(stem)
}

pub fn remove(name: &str) -> Result<()> {
    // só apaga arquivos de sounds/ (nunca os embutidos nem os do sistema)
    let Some(f) = with_ext(&user_dir().join(name)).filter(|f| f.parent() == Some(user_dir().as_path())) else {
        bail!("'{name}' não é um som seu (os embutidos e os do sistema não são apagados)");
    };
    std::fs::remove_file(f)?;
    Ok(())
}

// ───────────────────────── CLI ─────────────────────────
pub fn run_cmd(action: &str, rest: &[String], s: &mut Settings) -> Result<()> {
    match action {
        "play" => {
            let what = rest.first().context("uso: serp sound play EVENTO|ARQUIVO")?;
            if is_event(what) {
                // `play` de um evento obedece ao liga/desliga e ao "não perturbe" (é o que os atalhos e scripts usam)
                event(what);
            } else {
                ensure_builtin();
                let f = resolve(what).with_context(|| format!("som não encontrado: {what}"))?;
                play_file(&f, s.sounds.volume);
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            Ok(())
        }
        // chamado pelo dunst (script): app, resumo, corpo, ícone, urgência
        "notify" => {
            let app = rest.first().map(String::as_str).unwrap_or("");
            let urg = rest.get(4).map(String::as_str).unwrap_or("NORMAL");
            event(notification_event(app, urg));
            Ok(())
        }
        "list" => {
            println!("Sons: {}  ·  volume {}%  ·  mudo no \"não perturbe\": {}", if s.sounds.enabled { "LIGADOS" } else { "desligados" }, s.sounds.volume, if s.sounds.mute_on_dnd { "sim" } else { "não" });
            println!("\nEventos:");
            for (id, label, _) in EVENTS {
                let f = s.sounds.file(id).unwrap_or("");
                println!("  {id:<22} {label:<28} {}", if f.is_empty() { "(desligado)" } else { f });
            }
            println!("\nSons disponíveis:");
            for n in picker_items().into_iter().skip(1) {
                println!("  {n}");
            }
            Ok(())
        }
        "set" => {
            let (ev, file) = (rest.first().context("uso: serp sound set EVENTO ARQUIVO|off")?, rest.get(1).context("uso: serp sound set EVENTO ARQUIVO|off")?);
            if !is_event(ev) {
                bail!("evento desconhecido '{ev}' — use: {}", EVENTS.iter().map(|e| e.0).collect::<Vec<_>>().join(", "));
            }
            ensure_builtin();
            let v = if file == "off" || file == OFF_LABEL { String::new() } else { file.clone() };
            if !v.is_empty() && resolve(&v).is_none() {
                bail!("som não encontrado: {v} (veja `serp sound list`; adicione com `serp sound add ARQUIVO`)");
            }
            s.sounds.set_file(ev, &v);
            s.save()?;
            println!("{ev} → {}", if v.is_empty() { "(desligado)" } else { &v });
            Ok(())
        }
        "add" => {
            let name = add(rest.first().context("uso: serp sound add ARQUIVO [NOME]")?, rest.get(1).map(String::as_str))?;
            println!("adicionado: {name} (em {}). Use: serp sound set EVENTO \"{name}\"", user_dir().display());
            Ok(())
        }
        "remove" => {
            remove(rest.first().context("uso: serp sound remove NOME")?)?;
            println!("removido");
            Ok(())
        }
        "on" | "off" => {
            s.sounds.enabled = action == "on";
            s.save()?;
            println!("sons {}", if s.sounds.enabled { "ligados" } else { "desligados" });
            Ok(())
        }
        o => bail!("uso: serp sound play|list|set|add|remove|on|off|notify (recebi '{o}')"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sons_embutidos_geram_wav_valido() {
        for n in builtin_names() {
            let s = synth(n).unwrap_or_else(|| panic!("sem síntese para {n}"));
            let w = wav_bytes(&s);
            assert_eq!(&w[0..4], b"RIFF");
            assert_eq!(&w[8..16], b"WAVEfmt ");
            assert_eq!(w.len(), 44 + s.len() * 2);
            let peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            assert!(peak > 0.1 && peak <= 1.0, "{n}: pico {peak} (sem som ou estourado)");
            assert!(s.len() < RATE as usize * 2, "{n}: longo demais para um som de evento");
        }
        assert!(synth("nao-existe").is_none());
        // todo evento aponta para um som embutido real
        for (id, _, d) in EVENTS {
            assert!(builtin_names().contains(d), "evento {id}: padrão '{d}' não existe");
        }
    }

    #[test]
    fn eventos_unicos_e_com_campo_nas_configuracoes() {
        let mut ids: Vec<&str> = EVENTS.iter().map(|e| e.0).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), EVENTS.len());
        let s = Sounds::default();
        for (id, _, d) in EVENTS {
            assert_eq!(s.file(id), Some(*d), "campo do evento {id}");
        }
        assert_eq!(s.file("inexistente"), None);
    }

    #[test]
    fn decide_quando_tocar() {
        let mut s = Sounds::default();
        assert_eq!(should_play(&s, "lock", false), None, "desligado por padrão");
        s.enabled = true;
        assert_eq!(should_play(&s, "lock", false).as_deref(), Some("nori-lock"));
        assert_eq!(should_play(&s, "lock", true), None, "não perturbe");
        s.mute_on_dnd = false;
        assert!(should_play(&s, "lock", true).is_some());
        s.set_file("lock", "");
        assert_eq!(should_play(&s, "lock", false), None, "evento sem arquivo");
        assert_eq!(should_play(&s, "evento-x", false), None);
    }

    #[test]
    fn comando_do_player_por_ordem_de_preferencia() {
        let f = Path::new("/x/a.wav");
        let only = |p: &'static str| move |c: &str| c == p;
        let (prog, a) = player_command(f, 50, &only("pw-play")).unwrap();
        assert_eq!((prog.as_str(), a[0].as_str()), ("pw-play", "--volume=0.50"));
        let (prog, a) = player_command(f, 100, &only("paplay")).unwrap();
        assert_eq!((prog.as_str(), a[0].as_str()), ("paplay", "--volume=65536"));
        assert_eq!(player_command(f, 10, &only("canberra-gtk-play")).unwrap().0, "canberra-gtk-play");
        assert!(player_command(f, 10, &|_| false).is_none());
        assert_eq!(player_command(f, 900, &only("pw-play")).unwrap().1[0], "--volume=1.00", "volume limitado a 100");
    }

    #[test]
    fn notificacao_vira_o_evento_certo() {
        assert_eq!(notification_event("Spotify", "NORMAL"), "notification");
        assert_eq!(notification_event("Spotify", "CRITICAL"), "notification_critical");
        assert_eq!(notification_event("Bateria", "CRITICAL"), "battery_low");
        assert_eq!(notification_event("x", "LOW"), "notification");
    }

    #[test]
    fn adicionar_valida_nome_formato_e_remover_so_apaga_os_seus() {
        let _g = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("nori-snd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        unsafe { std::env::set_var("SERP_DIR", d.join("root")) };
        let wav = d.join("meu som.wav");
        std::fs::write(&wav, wav_bytes(&synth("nori-pop").unwrap())).unwrap();
        assert_eq!(add(wav.to_str().unwrap(), None).unwrap(), "meu som");
        assert!(user_dir().join("meu som.wav").is_file());
        assert!(resolve("meu som").is_some(), "acha sem extensão");
        assert!(add(wav.to_str().unwrap(), Some("../fora")).is_err());
        let txt = d.join("a.txt");
        std::fs::write(&txt, "x").unwrap();
        assert!(add(txt.to_str().unwrap(), None).is_err(), "formato");
        assert!(add("/nao/existe.wav", None).is_err());
        ensure_builtin();
        assert!(remove("nori-pop").is_err(), "embutido não se apaga");
        remove("meu som").unwrap();
        assert!(resolve("meu som").is_none());
        assert!(resolve("../../etc/passwd").is_none(), "sem escapar das pastas de sons");
        assert!(resolve("/etc/passwd").is_none(), "caminho absoluto só se for áudio");
        assert!(resolve(wav.to_str().unwrap()).is_some(), "caminho absoluto de áudio vale");
        let _ = std::fs::remove_dir_all(&d);
    }
}
