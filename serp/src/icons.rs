// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Ícones da barra: pacotes prontos + substituição individual.
use crate::config::Settings;

/// (chave, rótulo) na ordem em que aparecem nas configurações.
pub const ROLES: &[(&str, &str)] = &[
    ("power", "Energia"),
    ("settings", "Configurações (engrenagem)"),
    ("prev", "Faixa anterior"),
    ("play", "Play"),
    ("pause", "Pause"),
    ("next", "Próxima faixa"),
    ("wifi", "Rede (conectada)"),
    ("wifi_off", "Rede (desligada)"),
    ("bluetooth", "Bluetooth (ligado)"),
    ("bluetooth_off", "Bluetooth (desligado)"),
    ("volume", "Volume"),
    ("volume_muted", "Volume (mudo)"),
    ("battery", "Bateria"),
    ("battery_charging", "Bateria (carregando)"),
];

fn pack_icon(pack: &str, key: &str) -> &'static str {
    match (pack, key) {
        ("fontawesome", "power") => "\u{f011}",
        ("fontawesome", "settings") => "\u{f013}",
        ("fontawesome", "prev") => "\u{f048}",
        ("fontawesome", "play") => "\u{f04b}",
        ("fontawesome", "pause") => "\u{f04c}",
        ("fontawesome", "next") => "\u{f051}",
        ("fontawesome", "wifi") => "\u{f1eb}",
        ("fontawesome", "wifi_off") => "\u{f00d}",
        ("fontawesome", "bluetooth") => "\u{f294}",
        ("fontawesome", "bluetooth_off") => "\u{f00d}",
        ("fontawesome", "volume") => "\u{f028}",
        ("fontawesome", "volume_muted") => "\u{f026}",
        ("fontawesome", "battery") => "\u{f240}",
        ("fontawesome", "battery_charging") => "\u{f0e7}",
        ("minimal", "power") => "⏻",
        ("minimal", "settings") => "⚙",
        ("minimal", "prev") => "⏮",
        ("minimal", "play") => "▶",
        ("minimal", "pause") => "⏸",
        ("minimal", "next") => "⏭",
        ("minimal", "wifi") => "◉",
        ("minimal", "wifi_off") => "○",
        ("minimal", "bluetooth") => "◈",
        ("minimal", "bluetooth_off") => "◇",
        ("minimal", "volume") => "♪",
        ("minimal", "volume_muted") => "✕",
        ("minimal", "battery") => "▮",
        ("minimal", "battery_charging") => "⚡",
        ("ascii", "power") => "o",
        ("ascii", "settings") => "#",
        ("ascii", "prev") => "<<",
        ("ascii", "play") => ">",
        ("ascii", "pause") => "||",
        ("ascii", "next") => ">>",
        ("ascii", "wifi") => "W",
        ("ascii", "wifi_off") => "w",
        ("ascii", "bluetooth") => "B",
        ("ascii", "bluetooth_off") => "b",
        ("ascii", "volume") => "V",
        ("ascii", "volume_muted") => "m",
        ("ascii", "battery") => "%",
        ("ascii", "battery_charging") => "+",
        // material (padrão)
        (_, "power") => "\u{f0425}",
        (_, "settings") => "\u{f0493}",
        (_, "prev") => "\u{f04ae}",
        (_, "play") => "\u{f040a}",
        (_, "pause") => "\u{f03e4}",
        (_, "next") => "\u{f04ad}",
        (_, "wifi") => "\u{f05a9}",
        (_, "wifi_off") => "\u{f05aa}",
        (_, "bluetooth") => "\u{f00af}",
        (_, "bluetooth_off") => "\u{f00b2}",
        (_, "volume") => "\u{f057e}",
        (_, "volume_muted") => "\u{f0581}",
        (_, "battery") => "\u{f0079}",
        (_, "battery_charging") => "\u{f0084}",
        _ => "?",
    }
}

/// Ícone efetivo: o que o usuário definiu, ou o do pacote escolhido.
pub fn effective(s: &Settings, key: &str) -> String {
    let own = match key {
        "power" => &s.icons.power,
        "settings" => &s.icons.settings,
        "prev" => &s.icons.prev,
        "play" => &s.icons.play,
        "pause" => &s.icons.pause,
        "next" => &s.icons.next,
        "wifi" => &s.icons.wifi,
        "wifi_off" => &s.icons.wifi_off,
        "bluetooth" => &s.icons.bluetooth,
        "bluetooth_off" => &s.icons.bluetooth_off,
        "volume" => &s.icons.volume,
        "volume_muted" => &s.icons.volume_muted,
        "battery" => &s.icons.battery,
        "battery_charging" => &s.icons.battery_charging,
        _ => return "?".into(),
    };
    if own.trim().is_empty() { pack_icon(&s.icons.pack, key).to_string() } else { own.clone() }
}

/// Texto seguro para dentro de uma string do yuck.
pub fn yuck_safe(s: &str) -> String {
    s.replace(['"', '\\', '\n', '\r'], "")
}

/// Opções do seletor para um papel: primeiro "do pacote", depois o catálogo curado.
pub fn options(key: &str) -> Vec<String> {
    let mut v = vec!["(do pacote)".to_string()];
    if let Some((_, items)) = crate::icon_catalog::CATALOG.iter().find(|(k, _)| *k == key) {
        v.extend(items.iter().map(|(g, n)| format!("{g}  {n}")));
    }
    v
}

/// Rampas por nível, no pacote material (nf-md). `n` glifos, do pior ao melhor. Fora do material, ou com a opção
/// desligada, ou se você trocou o ícone base à mão, a rampa repete o ícone único: a barra não muda de aparência.
pub fn ramp(s: &Settings, role: &str) -> Vec<String> {
    let base = |k: &str| effective(s, k);
    let custom = |k: &str| match k {
        "wifi" => &s.icons.wifi,
        "volume" => &s.icons.volume,
        "battery" => &s.icons.battery,
        "battery_charging" => &s.icons.battery_charging,
        "bluetooth" => &s.icons.bluetooth,
        _ => &s.icons.pack,
    }
    .trim()
    .is_empty()
        == false;
    let material = s.icons.levels && s.icons.pack == "material" && !custom(role);
    let (glyphs, n): (&[&str], usize) = match role {
        // sinal 1-4 (wifi-strength-N)
        "wifi" => (&["\u{f091f}", "\u{f0922}", "\u{f0925}", "\u{f0928}"], 4),
        // baixo / médio / alto
        "volume" => (&["\u{f057f}", "\u{f0580}", "\u{f057e}"], 3),
        // 0-10 (índice = bateria/10): battery-outline, 10 … 90, cheia
        "battery" => (&["\u{f008e}", "\u{f007a}", "\u{f007b}", "\u{f007c}", "\u{f007d}", "\u{f007e}", "\u{f007f}", "\u{f0080}", "\u{f0081}", "\u{f0082}", "\u{f0079}"], 11),
        "battery_charging" => (&["\u{f089f}", "\u{f089c}", "\u{f0086}", "\u{f0087}", "\u{f0088}", "\u{f089d}", "\u{f0089}", "\u{f089e}", "\u{f008a}", "\u{f008b}", "\u{f0085}"], 11),
        _ => (&[], 1),
    };
    if material && !glyphs.is_empty() {
        glyphs.iter().map(|g| g.to_string()).collect()
    } else {
        vec![base(role); n]
    }
}

/// Ícone do bluetooth com dispositivo conectado.
pub fn bluetooth_connected(s: &Settings) -> String {
    if s.icons.levels && s.icons.pack == "material" && s.icons.bluetooth.trim().is_empty() { "\u{f00b1}".to_string() } else { effective(s, "bluetooth") }
}

/// Ethernet (cabo).
pub fn ethernet(s: &Settings) -> String {
    match s.icons.pack.as_str() {
        "material" if s.icons.levels => "\u{f0200}".into(),
        _ => effective(s, "wifi"),
    }
}

/// `["a","b",…]` para usar dentro de uma expressão do eww.
pub fn yuck_array(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|i| format!("\"{}\"", yuck_safe(i))).collect::<Vec<_>>().join(","))
}

#[cfg(test)]
mod tests_ramp {
    use super::*;

    #[test]
    fn rampas_do_material_tem_o_tamanho_certo() {
        let s = Settings::default();
        assert_eq!(ramp(&s, "wifi").len(), 4);
        assert_eq!(ramp(&s, "volume").len(), 3);
        assert_eq!(ramp(&s, "battery").len(), 11);
        assert_eq!(ramp(&s, "battery_charging").len(), 11);
        // todos distintos (cada nível tem o seu desenho)
        let w = ramp(&s, "wifi");
        assert!(w.iter().collect::<std::collections::HashSet<_>>().len() == 4);
    }

    #[test]
    fn sem_niveis_ou_com_icone_proprio_repete_o_icone_unico() {
        let mut s = Settings::default();
        s.icons.levels = false;
        let w = ramp(&s, "wifi");
        assert!(w.len() == 4 && w.iter().all(|g| *g == w[0]));
        let mut s2 = Settings::default();
        s2.icons.wifi = "X".into();
        assert_eq!(ramp(&s2, "wifi"), vec!["X"; 4]);
        let mut s3 = Settings::default();
        s3.icons.pack = "ascii".into();
        assert!(ramp(&s3, "volume").iter().all(|g| g == "V"));
    }

    #[test]
    fn array_do_yuck() {
        assert_eq!(yuck_array(&["a".into(), "b\"c".into()]), "[\"a\",\"bc\"]");
    }
}
