//! Ícones da barra: pacotes prontos + substituição individual.
use crate::config::Settings;

/// (chave, rótulo) na ordem em que aparecem nas configurações.
pub const ROLES: &[(&str, &str)] = &[
    ("power", "Energia"),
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
