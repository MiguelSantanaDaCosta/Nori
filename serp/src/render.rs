// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::{config::Settings, keybinds, palette::Palette, paths};
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::PathBuf;

type Vars = BTreeMap<String, String>;



/// Substitui `{{chave}}`; chave desconhecida é erro (evita arquivo gerado pela metade).
pub fn fill(name: &str, tpl: &str, vars: &Vars) -> Result<String> {
    let mut out = String::with_capacity(tpl.len());
    let mut rest = tpl;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        let Some(j) = after.find("}}") else { bail!("{name}: '{{{{' sem fechamento") };
        let key = after[..j].trim();
        match vars.get(key) {
            Some(v) => out.push_str(v),
            None => bail!("{name}: variável desconhecida '{key}'"),
        }
        rest = &after[j + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

fn b(v: bool) -> String {
    v.to_string()
}
fn dec(pct: u32) -> String {
    format!("{:.2}", pct.min(100) as f32 / 100.0)
}
fn alpha(pct: u32) -> String {
    format!("{:02x}", (pct.min(100) * 255 + 50) / 100)
}

/// Trechos do tema do launcher que dependem das opções (o rofi não tem "se"): estrutura, borda, grade e item selecionado.
pub fn launcher_theme(l: &crate::config::Launcher, base_pt: u32) -> Vec<(&'static str, String)> {
    let grid = l.layout == "grade";
    let panel = l.layout == "painel";
    let mut input = vec![];
    if l.avatar && !panel {
        input.push("avatar");
    }
    if l.search_icon {
        input.push("textbox-lupa");
    }
    input.push("entry");
    let mut main = vec![];
    if l.input_position == "bottom" {
        main.extend(["message", "listview", "inputbar"]);
    } else {
        main.extend(["inputbar", "message", "listview"]);
    }
    if l.mode_bar {
        main.push("mode-switcher");
    }
    let bcol = match l.border_color.as_str() {
        "secondary" | "tertiary" | "outline" => l.border_color.clone(),
        _ => "primary".into(),
    };
    let sel = match l.selected.as_str() {
        "barra" => "background-color: @surface; text-color: @text; border: 0 0 0 4px solid; border-color: @primary;",
        "contorno" => "background-color: transparent; text-color: @text; border: 2px solid; border-color: @primary;",
        _ => "background-color: @primary; text-color: @on-primary;",
    };
    let user = std::env::var("USER").unwrap_or_else(|_| "você".into());
    let greet = l.greeting.replace("{user}", &user).replace('"', "'");
    let drun_fmt = if l.two_line && !grid { "{name}  <span size='small' alpha='62%'>{comment}</span>" } else { "{name}" };
    vec![
        ("launcher_side", if panel { "[ side-panel, content ]" } else { "[ content ]" }.into()),
        ("launcher_main", format!("[ {} ]", main.join(", "))),
        ("launcher_input_children", format!("[ {} ]", input.join(", "))),
        ("launcher_border", format!("{}px solid", l.border)),
        ("launcher_border_color", format!("@{bcol}")),
        ("launcher_columns", if grid { l.columns.clamp(2, 6) } else { 1 }.to_string()),
        ("launcher_orient", if grid { "vertical" } else { "horizontal" }.into()),
        ("launcher_text_align", if grid { "0.5" } else { "0.0" }.into()),
        ("launcher_sel", sel.into()),
        ("launcher_icon_size", (if grid { l.icon_size.max(40) } else { l.icon_size }).to_string()),
        ("launcher_item_radius", l.item_radius.to_string()),
        ("launcher_padding", l.padding.to_string()),
        ("launcher_font_pt", (if l.font_size == 0 { base_pt } else { l.font_size }).to_string()),
        ("launcher_drun_fmt", drun_fmt.into()),
        ("launcher_greet", greet),
        ("launcher_hints_show", if l.hints { "true" } else { "false" }.into()),
        ("launcher_width_total", (if panel { l.width + 230 } else { l.width }).to_string()),
    ]
}

const RINGS_DEF: &str = r#"(defwidget stat [label value unit]
  (box :class "stat" :orientation "v" :space-evenly false :spacing 6 :halign "center"
    (box :class "ring-box"
      (circular-progress :class "ring" :value value :thickness 7 :start-at 75 :clockwise true
        (label :class "ring-val" :text "${round(value, 0)}${unit}")))
    (label :class "stat-label" :text label)))
(defwidget statlist []
  (box :class "stats" :orientation "h" :space-evenly false :spacing 16 :halign "start"
    (box :visible {{cv_cpu}} (stat :label "CPU" :value {stats.cpu} :unit "%"))
    (box :visible {{cv_ram}} (stat :label "RAM" :value {stats.ram} :unit "%"))
    (box :visible {{cv_disk}} (stat :label "DISCO" :value {stats.disk} :unit "%"))
    (box :visible {{cv_temp}} (stat :label "TEMP" :value {stats.temp} :unit "°"))))"#;

const BARS_DEF: &str = r#"(defwidget stat [label value unit]
  (box :class "stat-bar" :orientation "v" :space-evenly false :spacing 4
    (box :orientation "h" :space-evenly false
      (label :class "stat-label" :hexpand true :halign "start" :text label)
      (label :class "stat-val" :text "${round(value, 0)}${unit}"))
    (progress :class "bar-prog" :value value :orientation "h")))
(defwidget statlist []
  (box :class "stats" :orientation "v" :space-evenly false :spacing 10
    (box :visible {{cv_cpu}} (stat :label "CPU" :value {stats.cpu} :unit "%"))
    (box :visible {{cv_ram}} (stat :label "RAM" :value {stats.ram} :unit "%"))
    (box :visible {{cv_disk}} (stat :label "DISCO" :value {stats.disk} :unit "%"))
    (box :visible {{cv_temp}} (stat :label "TEMP" :value {stats.temp} :unit "°"))))"#;

/// Tamanho estimado (px) da janela do canvas; o conteúdo fica no canto escolhido, a sobra é transparente.
pub fn canvas_size(s: &Settings) -> (f32, f32) {
    let c = &s.canvas;
    let sc = c.scale.clamp(60, 200) as f32 / 100.0;
    let n_stats = [c.cpu, c.ram, c.disk, c.temp].iter().filter(|x| **x).count() as f32;
    let rings = c.style != "bars";
    let weather = c.weather && s.weather.enabled;
    let gap = 20.0 * sc;
    let mut h = 44.0 * sc;
    let mut blocks = 0.0_f32;
    if c.clock {
        h += 100.0 * sc;
        blocks += 1.0;
    }
    if n_stats > 0.0 {
        h += if rings { 125.0 * sc } else { n_stats * 40.0 * sc };
        blocks += 1.0;
    }
    if weather {
        h += 36.0 * sc;
        blocks += 1.0;
    }
    if c.media {
        h += 24.0 * sc;
        blocks += 1.0;
    }
    h += (blocks - 1.0).max(0.0) * gap;
    let w = if rings { (n_stats * 100.0 * sc + 60.0 * sc).max(300.0 * sc) } else { 320.0 * sc };
    (w.min(900.0), h.clamp(80.0, 1000.0))
}

/// Variáveis do canvas (widgets atrás das janelas).
fn canvas_vars(s: &Settings, v: &mut Vars) {
    let c = &s.canvas;
    let sc = c.scale.clamp(60, 200) as f32 / 100.0;
    let n_stats = [c.cpu, c.ram, c.disk, c.temp].iter().filter(|x| **x).count() as f32;
    let rings = c.style != "bars";
    let weather = c.weather && s.weather.enabled;
    let gap = 20.0 * sc;

    let (w, h) = canvas_size(s);
    // posição: a margem soma a reserva da barra do lado em que ela estiver
    let bar_side = if s.bar.enabled { s.bar.position.as_str() } else { "" };
    let res = |side: &str| -> i32 { if bar_side == side { (s.bar.margin + s.bar.width) as i32 } else { 0 } };
    let (mx, my) = (c.margin_x as i32, c.margin_y as i32);
    let (anchor, x, y, align) = match c.position.as_str() {
        "top-left" => ("top left", mx + res("left"), my + res("top"), r#":halign "start" :valign "start""#),
        "bottom-left" => ("bottom left", mx + res("left"), -(my + res("bottom")), r#":halign "start" :valign "end""#),
        "bottom-right" => ("bottom right", -(mx + res("right")), -(my + res("bottom")), r#":halign "end" :valign "end""#),
        "center" => ("center", 0, 0, r#":halign "center" :valign "center""#),
        _ => ("top right", -(mx + res("right")), my + res("top"), r#":halign "end" :valign "start""#),
    };
    let mut put = |k: &str, val: String| {
        v.insert(k.to_string(), val);
    };
    put("cv_anchor", anchor.into());
    put("cv_x", format!("{x}px"));
    put("cv_y", format!("{y}px"));
    put("cv_w", format!("{}", w.round() as i32));
    put("cv_h", format!("{}", h.round() as i32));
    put("cv_align", align.into());
    put("cv_gap", format!("{}", gap.round() as i32));
    put("cv_scale_dec", format!("{sc:.2}"));
    put("cv_opacity_dec", dec(c.opacity));
    put("cv_clock", b(c.clock));
    for (k, on) in [("cpu", c.cpu), ("ram", c.ram), ("disk", c.disk), ("temp", c.temp)] {
        put(&format!("cv_{k}"), b(on));
    }
    put("cv_stats_any", b(n_stats > 0.0));
    put("cv_weather", b(weather));
    put("cv_media", b(c.media));
    // só roda os coletores quando o canvas está aberto e o módulo ligado
    put("cv_run_stats", b(c.enabled && n_stats > 0.0));
    put("cv_run_media", b(c.enabled && c.media));
    let def = if rings { RINGS_DEF } else { BARS_DEF };
    // as variáveis cv_* dentro do bloco precisam ser resolvidas na hora
    let mut resolved = def.to_string();
    for k in ["cv_cpu", "cv_ram", "cv_disk", "cv_temp"] {
        let val = v.get(k).cloned().unwrap_or_else(|| "false".into());
        resolved = resolved.replace(&format!("{{{{{k}}}}}"), &val);
    }
    v.insert("stat_def".into(), resolved);
}

pub fn vars(s: &Settings, pal: &Palette) -> Vars {
    let mut v: Vars = pal.clone();
    let mut put = |k: &str, val: String| {
        v.insert(k.to_string(), val);
    };

    // cores como "r;g;b" (o fastfetch quer assim) e a raiz do projeto
    for (k, hexv) in pal.iter() {
        let h = hexv.trim_start_matches('#');
        if h.len() == 6 {
            let n = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(128);
            put(&format!("{k}_rgb"), format!("{};{};{}", n(0), n(2), n(4)));
        }
    }
    put("root", paths::root().display().to_string());
    // aparência
    put("gap", s.appearance.gap.to_string());
    put("border_width", s.appearance.border_width.to_string());
    put("corner_radius", s.appearance.corner_radius.to_string());
    // canvas "ver através": sem blur nas janelas para os widgets de trás aparecerem nítidos
    let blur_on = s.appearance.blur && !(s.canvas.enabled && s.canvas.see_through);
    put("blur", b(blur_on));
    put("blur_method", if blur_on { "dual_kawase" } else { "none" }.into());
    put("blur_strength", s.appearance.blur_strength.to_string());
    put("shadows", b(s.appearance.shadows));
    put("shadow_radius", s.appearance.shadow_radius.to_string());
    put("inactive_opacity", dec(s.appearance.inactive_opacity));
    put("focus_follows_mouse", b(s.appearance.focus_follows_mouse));
    let cur = &s.appearance.cursor_theme;
    put(
        "cursor_cmd",
        if cur.is_empty() || cur == "default" {
            "true".to_string()
        } else {
            format!("printf 'Xcursor.theme: {cur}\\nXcursor.size: {}\\n' | xrdb -merge", s.appearance.cursor_size)
        },
    );
    put("anim_rule", crate::motion::rules(s));
    put("inactive_rule", crate::motion::inactive_rule(s));
    put("lock_anim", crate::motion::lock_anim(s));

    // fontes / terminal
    put("font_ui", s.fonts.ui.clone());
    put("font_ui_size", s.fonts.ui_size.to_string());
    put("font_ui_pt", s.fonts.ui_size.saturating_sub(1).max(6).to_string());
    put("font_mono", s.fonts.mono.clone());
    put("font_mono_size", s.fonts.mono_size.to_string());
    put("term_opacity", dec(s.terminal.opacity));
    put("term_blur", b(s.terminal.blur));
    put("term_blur_kitty", if s.terminal.blur { "32" } else { "0" }.into());
    put("term_padding", s.terminal.padding.to_string());

    // launcher
    let (loc, yoff) = match s.launcher.position.as_str() {
        "top" => ("north", 60),
        "bottom" => ("south", 60),
        _ => ("center", 0),
    };
    put("launcher_loc", loc.into());
    put("launcher_yoff", yoff.to_string());
    put("launcher_width", s.launcher.width.to_string());
    put("launcher_radius", s.launcher.radius.to_string());
    put("launcher_alpha", alpha(s.launcher.opacity));
    put("launcher_lines", s.launcher.lines.to_string());
    put("launcher_icons", b(s.launcher.icons));
    put("launcher_icon_theme", s.launcher.icon_theme.clone());
    put("launcher_placeholder", s.launcher.placeholder.replace('"', "'"));
    for (k, val) in launcher_theme(&s.launcher, s.fonts.ui_size.saturating_sub(1).max(6)) {
        put(k, val);
    }

    // barra
    let m = s.bar.margin;
    let w = s.bar.width;
    let len = format!("{}%", s.bar.length.clamp(10, 100));
    let wpx = format!("{w}px");
    // No eww (X11) o offset é medido a partir da âncora para FORA da tela quando a âncora é
    // direita/base; por isso lá ele precisa ser negativo para ficar dentro.
    let (o, anchor, x, y, bw, bh, side) = match s.bar.position.as_str() {
        "right" => ("v", "right center", -(m as i32), 0, wpx, len, "right"),
        "top" => ("h", "top center", 0, m as i32, len, wpx, "top"),
        "bottom" => ("h", "bottom center", 0, -(m as i32), len, wpx, "bottom"),
        _ => ("v", "left center", m as i32, 0, wpx, len, "left"),
    };
    let vertical = o == "v";
    put("o", o.into());
    put("bar_anchor", anchor.into());
    put("bar_x", format!("{x}px"));
    put("bar_y", format!("{y}px"));
    put("bar_w", bw);
    put("bar_h", bh);
    put("bar_side", side.into());
    put("bar_reserve", (m + w).to_string());
    put("bar_opacity", dec(s.bar.opacity));
    let islands = s.bar.style != "solid";
    put("pill_opacity", dec(s.bar.island_opacity));
    // a bolinha da barra tem tempo próprio e curto: acompanhar os ~1 s da animação das janelas deixava a barra com cara de atrasada
    put("ws_ms", s.bar.ws_anim_ms.to_string());
    put("ws_curve", "cubic-bezier(0.2, 0.9, 0.2, 1)".into());
    put("bar_widget", if islands { "bar-islands" } else { "bar" }.into());
    // dados extras só rodam quando algum módulo da barra os usa
    let mo_ = &s.bar.modules;
    let hz = !vertical && islands;
    let cv = &s.canvas;
    let cv_stats = cv.enabled && (cv.cpu || cv.ram || cv.disk || cv.temp);
    put("cv_run_stats", b(cv_stats || (hz && mo_.sysmon)));
    put("cv_run_media", b((cv.enabled && cv.media) || (hz && mo_.media)));
    put("bar_radius", s.bar.radius.to_string());
    put("bar_width", w.to_string());
    let (ca, fa, sa, ea) = if vertical {
        (r#":halign "center""#, r#":valign "fill""#, r#":valign "start""#, r#":valign "end""#)
    } else {
        (r#":valign "center""#, r#":halign "fill""#, r#":halign "start""#, r#":halign "end""#)
    };
    put("center_attr", ca.into());
    put("fill_attr", fa.into());
    put("start_attr", sa.into());
    put("end_attr", ea.into());
    let mo = &s.bar.modules;
    for (k, on) in [
        ("power", mo.power),
        ("workspaces", mo.workspaces),
        ("media", mo.media),
        ("clock", mo.clock),
        ("weather", mo.weather && s.weather.enabled),
        ("keyboard", mo.keyboard),
        ("network", mo.network),
        ("bluetooth", mo.bluetooth),
        ("volume", mo.volume),
        ("battery", mo.battery),
        ("settings", mo.settings),
        ("title", mo.title),
        ("sysmon", mo.sysmon),
        ("git", mo.git),
        ("containers", mo.containers),
        ("ports", mo.ports),
        ("vpn", mo.vpn),
        ("disks", mo.disks),
        ("resources", mo.resources),
    ] {
        put(&format!("show_{k}"), b(on));
    }
    put("clock_h", if s.bar.clock_24h { "%H" } else { "%I" }.into());
    put("show_seconds", b(s.bar.show_seconds));
    let numbers = s.bar.workspace_style == "numbers";
    put("ws_class", if numbers { "num" } else { "" }.into());
    put("ws_label", if numbers { r#"(label :text "${w.id}")"# } else { "" }.into());
    let any_dev = mo.git || mo.containers || mo.ports || mo.vpn || mo.disks;
    put("run_dev", b(any_dev));
    put("dev_interval", s.dev.interval.max(2).to_string());
    for (k, v) in [("git", &s.dev.icon_git), ("containers", &s.dev.icon_containers), ("ports", &s.dev.icon_ports), ("vpn", &s.dev.icon_vpn), ("disks", &s.dev.icon_disks), ("resources", &s.dev.icon_resources)] {
        put(&format!("dev_ic_{k}"), crate::icons::yuck_safe(v));
    }
    put("ghostty_ligatures", if s.fonts.ligatures { "" } else { "font-feature = -calt\nfont-feature = -liga\nfont-feature = -dlig" }.into());
    put("kitty_ligatures", if s.fonts.ligatures { "never" } else { "always" }.into());
    put("run_weather", b((mo.weather || (s.canvas.enabled && s.canvas.weather)) && s.weather.enabled));
    put("weather_interval", s.weather.interval_min.max(1).to_string());

    // ícones por nível: o eww escolhe o glifo pelo estado (sinal do wifi, volume, bateria, bluetooth conectado)
    for k in ["wifi", "volume", "battery", "battery_charging"] {
        put(&format!("ramp_{k}"), crate::icons::yuck_array(&crate::icons::ramp(s, k)));
    }
    put("ic_bluetooth_connected", crate::icons::yuck_safe(&crate::icons::bluetooth_connected(s)));
    put("ic_ethernet", crate::icons::yuck_safe(&crate::icons::ethernet(s)));
    for (k, _) in crate::icons::ROLES {
        put(&format!("ic_{k}"), crate::icons::yuck_safe(&crate::icons::effective(s, k)));
    }
    // notificações: lado oposto ao da barra, a menos que o usuário escolha
    let origin = match (s.notifications.position.as_str(), s.bar.position.as_str()) {
        ("auto", "right") => "top-left",
        ("auto", "top") => "bottom-right",
        ("auto", _) => "top-right",
        (p, _) => p,
    };
    // uma sessão de tmux por terminal: o terminal passa a executar scripts/tmux-term.sh no lugar do shell (só com a opção ligada e o tmux instalado)
    {
        let on = s.tmux.auto_session && crate::tmuxcfg::tmux_present();
        let script = paths::root().join("scripts/tmux-term.sh").display().to_string();
        put("tmux_term_kitty", if on { format!("shell {script}") } else { String::new() });
        put("tmux_term_ghostty", if on { format!("command = {script}") } else { String::new() });
    }
    // som de notificação: o dunst chama este script (app, resumo, corpo, ícone, urgência) com cada notificação
    put("dunst_sound", if s.sounds.enabled { format!("    script = \"{}\"", paths::root().join("scripts/notify-sound.sh").display()) } else { String::new() });
    put("dunst_origin", origin.into());
    put("dunst_offset", format!("({}, {})", s.notifications.offset_x, s.notifications.offset_y));
    let n = &s.notifications;
    put("dunst_timeout", n.timeout.to_string());
    put("dunst_width", n.width.to_string());
    put("dunst_icon", n.icon_size.to_string());
    put("nori_icon", paths::root().join("generated/nori.png").display().to_string());
    put("nori_big", paths::root().join("generated/nori-grande.png").display().to_string());
    put("dunst_max", n.max_visible.to_string());
    {
        // fundo integrado ao matugen: base do tema + um toque do container primário; crítico usa o container de erro
        let g = |k: &str, d: &str| pal.get(k).cloned().unwrap_or_else(|| d.to_string());
        let t = n.tint.min(100) as f64 / 100.0;
        let al = alpha(n.opacity);
        let (bg, sf, pc) = (g("bg", "#181825"), g("surface", "#313244"), g("primary_container", "#45475a"));
        put("n_bg_normal", format!("{}{al}", crate::themes::mix(&bg, &pc, t)));
        put("n_bg_low", format!("{}{al}", crate::themes::mix(&bg, &sf, 0.7 * (1.0 - t * 0.5))));
        put("n_bg_crit", format!("{}{al}", crate::themes::mix(&bg, &g("error_container", "#8c1d18"), (0.55 + t).min(1.0))));
        put("n_fg_normal", crate::themes::mix(&g("text", "#cdd6f4"), &g("on_primary_container", "#e6e0e9"), 0.35));
        put("n_frame", n.frame.to_string());
        put("n_format", if n.show_app { "<span size='small' alpha='60%%'>%a</span>\\n<b>%s</b>\\n%b".into() } else { "<b>%s</b>\\n%b".to_string() });
        let gdir = paths::root().join("generated");
        let (low, norm, crit) = if n.mascot { ("nori-sono.png", "nori.png", "nori-brava.png") } else { ("nori.png", "nori.png", "nori.png") };
        put("n_icon_low", gdir.join(low).display().to_string());
        put("n_icon_norm", gdir.join(norm).display().to_string());
        put("n_icon_crit", gdir.join(crit).display().to_string());
        put("n_icon_radius", (n.icon_size / 4).to_string());
    }
    put("dunst_progress", b(n.progress_bar));
    let right = if ["close_current", "close_all", "context", "do_action"].contains(&n.right_click.as_str()) { n.right_click.as_str() } else { "close_current" };
    put("dunst_right", right.into());
    put("battery_circle", b(s.bar.battery_style == "circle"));
    put("battery_icon", b(s.bar.battery_style != "circle"));
    put("bat_low", s.battery.low.to_string());
    put("launcher_calc", b(s.launcher.calculator));
    put("app_rules", crate::lists::render_picom_rules(s));
    put("bspc_rules", crate::lists::render_bspc_rules(s));
    canvas_vars(s, &mut v);
    v
}

macro_rules! tpl {
    ($f:literal) => {
        include_str!(concat!("../templates/", $f))
    };
}

/// (arquivo de saída, nome do template, conteúdo do template)
fn outputs(flavor: crate::picomx::Flavor) -> Vec<(PathBuf, &'static str, &'static str)> {
    let r = paths::root();
    let picom = match flavor {
        crate::picomx::Flavor::Stock => ("picom.conf.tpl", tpl!("picom.conf.tpl")),
        crate::picomx::Flavor::FtLabs => ("picom-ftlabs.conf.tpl", tpl!("picom-ftlabs.conf.tpl")),
    };
    vec![
        (r.join("picom/picom.conf"), picom.0, picom.1),
        (r.join("eww/eww.yuck"), "eww.yuck.tpl", tpl!("eww.yuck.tpl")),
        (r.join("eww/vars.scss"), "vars.scss.tpl", tpl!("vars.scss.tpl")),
        (r.join("rofi/launcher.rasi"), "launcher.rasi.tpl", tpl!("launcher.rasi.tpl")),
        (r.join("rofi/power.rasi"), "power.rasi.tpl", tpl!("power.rasi.tpl")),
        (r.join("rofi/wallpaper.rasi"), "wallpaper.rasi.tpl", tpl!("wallpaper.rasi.tpl")),
        (r.join("rofi/clipboard.rasi"), "clipboard.rasi.tpl", tpl!("clipboard.rasi.tpl")),
        (r.join("dunst/dunstrc"), "dunstrc.tpl", tpl!("dunstrc.tpl")),
        (r.join("generated/bspwm.sh"), "bspwm.sh.tpl", tpl!("bspwm.sh.tpl")),
        (r.join("generated/kitty-colors.conf"), "kitty.conf.tpl", tpl!("kitty.conf.tpl")),
        (r.join("generated/ghostty-colors"), "ghostty.tpl", tpl!("ghostty.tpl")),
        (r.join("generated/gtk.css"), "gtk.css.tpl", tpl!("gtk.css.tpl")),
        (r.join("generated/lock-color"), "lock-color.tpl", tpl!("lock-color.tpl")),
        (r.join("generated/fastfetch.jsonc"), "fastfetch.jsonc.tpl", tpl!("fastfetch.jsonc.tpl")),
    ]
}

/// Renderiza tudo em memória. Falha antes de escrever qualquer coisa.
pub fn render_all(s: &Settings, pal: &Palette) -> Result<Vec<(PathBuf, String)>> {
    let mut v = vars(s, pal);
    let flavor = crate::picomx::detect();
    v.insert("ft_fading".into(), (s.appearance.animations && (s.motion.open || s.motion.close)).to_string());
    v.insert("ft_opacity_rules".into(), crate::lists::render_picom_opacity_legacy(s));
    v.insert("ft_anim".into(), crate::motion::ftlabs_block(s));
    let mut out = Vec::new();
    // fastfetch: se você tem o seu próprio fastfetch.user.jsonc, ele vale no lugar do modelo (as {{cores}} continuam funcionando
    // nele) e o serp NUNCA o grava; assim as suas edições não são sobrescritas a cada `serp apply`
    let user_ff = std::fs::read_to_string(paths::root().join("fastfetch.user.jsonc")).ok();
    for (path, name, tpl) in outputs(flavor) {
        let text = match (&user_ff, name) {
            (Some(u), "fastfetch.jsonc.tpl") => fill("fastfetch.user.jsonc", u, &v)?,
            _ => fill(name, tpl, &v)?,
        };
        out.push((path, text));
    }
    out.push((paths::root().join("generated/nori-logo.ans"), crate::fetch::static_logo(&crate::fetch::Theme::from_map(pal, ""), &crate::fetch::Logo::choose(&s.fetch.logo, &s.fetch.logo_file, &s.fetch.style).0)));
    out.push((paths::root().join("sxhkd/sxhkdrc"), keybinds::render_sxhkdrc(s)));
    out.push((crate::night::conf_path(), crate::night::render_conf(s)));
    out.push((crate::tmuxcfg::generated_path(), if s.tmux.enabled { crate::tmuxcfg::render_conf(s, pal) } else { "# tema do tmux desligado (nori → Tmux)\n".to_string() }));
    out.push((paths::root().join("generated/autostart.sh"), crate::lists::render_autostart(s)));
    Ok(out)
}

/// Grava só o que mudou; devolve os arquivos alterados.
pub fn write_all(files: Vec<(PathBuf, String)>) -> Result<Vec<PathBuf>> {
    let mut changed = Vec::new();
    for (path, content) in files {
        if std::fs::read_to_string(&path).map(|old| old == content).unwrap_or(false) {
            continue;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, content)?;
        changed.push(path);
    }
    Ok(changed)
}
